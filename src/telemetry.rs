//! Logging: what the process prints, and one line for every request.

use std::{
    fmt,
    io::{IsTerminal, stdout},
    time::Instant,
};

use topcoat::{
    Error, Result,
    context::Cx,
    router::{
        Body, Layer, LayerFuture, Next, Path, StatusCode,
        error::RewriteError,
        request::{client_ip, method, uri},
        response::{IntoResponse, Response},
        try_endpoint,
    },
};
use tracing::{
    Instrument, Level, Metadata, Subscriber, debug, error, error_span,
    field::{Field, Visit},
    info,
    level_filters::LevelFilter,
};
use tracing_subscriber::{
    EnvFilter,
    field::{RecordFields, VisitOutput},
    filter::filter_fn,
    fmt::{
        FormatFields, MakeWriter,
        format::{DefaultVisitor, Writer},
    },
    layer::SubscriberExt,
    util::SubscriberInitExt,
};

/// Where Topcoat serves the bundled assets, such as the stylesheet.
pub const ASSETS: &str = "/_topcoat/assets/";

/// Starts logging to standard output, filtered by the `RUST_LOG` environment variable.
///
/// Without `RUST_LOG`, everything from `info` up is printed. A directive that cannot be
/// parsed is reported on standard error and skipped, so a typo does not stop the application.
pub fn init() {
    let filter = EnvFilter::builder()
        .with_default_directive(LevelFilter::INFO.into())
        .from_env_lossy();
    subscriber(filter, stdout().is_terminal(), stdout).init();
}

fn subscriber<W>(filter: EnvFilter, ansi: bool, writer: W) -> impl Subscriber + Send + Sync
where
    W: for<'w> MakeWriter<'w> + Send + Sync + 'static,
{
    tracing_subscriber::registry()
        .with(filter)
        .with(filter_fn(|metadata| !prints_records(metadata)))
        .with(
            tracing_subscriber::fmt::layer()
                .fmt_fields(FirstLineOfErrors)
                .with_ansi(ansi)
                .with_writer(writer),
        )
}

/// Whether an event can contain records from the database, which hold names and notes.
/// Toasty prints the result of every statement at the `trace` level.
fn prints_records(metadata: &Metadata<'_>) -> bool {
    *metadata.level() == Level::TRACE && metadata.target().starts_with("toasty::engine")
}

/// Formats fields like the default, but keeps only the first line of an `error`.
///
/// PostgreSQL's message is on that line. The `DETAIL` below it quotes the values of the
/// row, and Toasty puts both in its own events.
struct FirstLineOfErrors;

impl<'w> FormatFields<'w> for FirstLineOfErrors {
    fn format_fields<R: RecordFields>(&self, writer: Writer<'w>, fields: R) -> fmt::Result {
        let mut visitor = FirstLineVisitor(DefaultVisitor::new(writer, true));
        fields.record(&mut visitor);
        visitor.0.finish()
    }
}

struct FirstLineVisitor<'w>(DefaultVisitor<'w>);

impl Visit for FirstLineVisitor<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "error" {
            let text = format!("{value:?}");
            self.0
                .record_debug(field, &format_args!("{}", first_line(&text)));
        } else {
            self.0.record_debug(field, value);
        }
    }
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or_default()
}

/// Logs the method, path, client address, status, and duration of every request, and puts
/// everything logged while handling it in the same span. The duration ends when the response
/// is ready, before its body is sent.
///
/// Register it last, so it runs outside the other layers. Requests that never reach the
/// layers are not logged: Topcoat rejects cross-origin ones before them.
pub struct RequestLogLayer;

impl Layer for RequestLogLayer {
    fn path(&self) -> Option<&Path> {
        None
    }

    fn handle<'a>(&'a self, cx: &'a Cx, body: Body, next: Next<'a>) -> LayerFuture<'a> {
        // The route's pattern, or the requested path if no route matched. The query string is
        // left out, because it can hold what people entered.
        let path = match try_endpoint(cx) {
            // Topcoat writes the root path as an empty string.
            Some(endpoint) if endpoint.path().is_empty() => "/",
            Some(endpoint) => endpoint.path().as_str(),
            None => uri(cx).path(),
        };
        // At the `error` level, so that a filter that shows only errors still shows which
        // request they belong to.
        let span = error_span!(
            "request",
            method = %method(cx),
            path,
            client_ip = client_ip(cx).map(tracing::field::display),
        );
        Box::pin(
            async move {
                let mut log = RequestLog::start(path.starts_with(ASSETS));
                let result = next.run(cx, body).await;
                log.finish(cx, &result);
                result
            }
            .instrument(span),
        )
    }
}

/// Logs how a request ended, also when its future is dropped before it returns.
struct RequestLog {
    start: Instant,
    asset: bool,
    finished: bool,
}

impl RequestLog {
    fn start(asset: bool) -> Self {
        Self {
            start: Instant::now(),
            asset,
            finished: false,
        }
    }

    fn duration_ms(&self) -> f64 {
        self.start.elapsed().as_micros() as f64 / 1000.0
    }

    fn finish(&mut self, cx: &Cx, result: &Result<Response>) {
        self.finished = true;
        let duration_ms = self.duration_ms();
        let (status, cause) = match result {
            Ok(response) => (response.status(), None),
            // The router handles the request again at another path, and that is logged too.
            Err(error) if error.is::<RewriteError>() => {
                debug!(duration_ms, "{error}");
                return;
            }
            Err(error) => (error_status(cx, error), Some(error)),
        };

        let code = status.as_u16();
        if status.is_server_error() {
            let error = cause.map(|error| tracing::field::display(describe(error)));
            error!(status = code, duration_ms, error, "request failed");
        } else if self.asset && status.is_success() {
            debug!(status = code, duration_ms, "request finished");
        } else {
            info!(status = code, duration_ms, "request finished");
        }
    }
}

impl Drop for RequestLog {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        let duration_ms = self.duration_ms();
        if std::thread::panicking() {
            // The router answers with this status. The panic hook prints the message.
            error!(status = 500, duration_ms, "request panicked");
        } else {
            // The client disconnected, or the browser no longer needs the result.
            info!(duration_ms, "request cancelled");
        }
    }
}

/// The status the router answers `error` with. Redirects and "not found" are errors too.
fn error_status(cx: &Cx, error: &Error) -> StatusCode {
    error
        .clone()
        .into_response(cx)
        .map_or(StatusCode::INTERNAL_SERVER_ERROR, |response| {
            response.status()
        })
}

/// Joins the first line of `error` and of each of its causes. Skips a cause that is already
/// one of the joined parts, because Toasty's errors include their causes.
fn describe(error: &Error) -> String {
    let mut text = String::new();
    for cause in error.chain() {
        let cause = cause.to_string();
        let cause = first_line(&cause);
        // Compares whole parts: "timeout" is not in "timeout waiting for server".
        if !format!(": {text}: ").contains(&format!(": {cause}: ")) {
            if !text.is_empty() {
                text.push_str(": ");
            }
            text.push_str(cause);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use std::{
        future::pending,
        io,
        sync::{Arc, Mutex},
        task::{Context, Waker},
    };

    use topcoat::router::{
        RemoteAddr, Router,
        error::{SeeOther, bad_request, rewrite, see_other, service_unavailable},
        request::Request,
        route,
    };

    use super::*;
    use crate::app::trusted_proxies;

    /// Collects what is logged.
    #[derive(Clone, Default)]
    struct Output(Arc<Mutex<Vec<u8>>>);

    impl io::Write for Output {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// An error like the ones from tokio-postgres, which quote the row below the message.
    #[derive(Debug)]
    struct DuplicateName;

    impl fmt::Display for DuplicateName {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("ERROR: duplicate key\nDETAIL: Key (name)=(Sato) already exists.")
        }
    }

    impl std::error::Error for DuplicateName {}

    #[route(GET "/test/items/{id}")]
    async fn item(cx: &Cx) -> Result<&'static str> {
        info!("inside");
        Ok("ok")
    }

    #[route(GET "/test/redirect-ok")]
    async fn redirect_ok(cx: &Cx) -> Result<SeeOther> {
        Ok(see_other("/"))
    }

    #[route(GET "/test/redirect-err")]
    async fn redirect_err(cx: &Cx) -> Result<&'static str> {
        Err(see_other("/").into())
    }

    #[route(GET "/test/bad-request")]
    async fn invalid(cx: &Cx) -> Result<&'static str> {
        Err(bad_request("no").into())
    }

    #[route(GET "/test/unavailable")]
    async fn unavailable(cx: &Cx) -> Result<&'static str> {
        Err(service_unavailable(1).into())
    }

    #[route(GET "/test/failure")]
    async fn failure(cx: &Cx) -> Result<&'static str> {
        let error = toasty::Error::driver_operation_failed(DuplicateName);
        Err(Error::from(error).context("saving failed"))
    }

    #[route(GET "/test/panic")]
    async fn panics(cx: &Cx) -> Result<&'static str> {
        panic!("boom")
    }

    #[route(GET "/test/rewrite")]
    async fn rewritten(cx: &Cx) -> Result<&'static str> {
        Err(rewrite("/test/items/2", Body::empty()).into())
    }

    #[route(GET "/test/pending")]
    async fn never(cx: &Cx) -> Result<&'static str> {
        pending().await
    }

    fn router() -> Router {
        Router::builder()
            .route(item)
            .route(redirect_ok)
            .route(redirect_err)
            .route(invalid)
            .route(unavailable)
            .route(failure)
            .route(panics)
            .route(rewritten)
            .route(never)
            .layer(RequestLogLayer)
            .build()
    }

    fn get(uri: &str) -> Request {
        let mut request = Request::new(Body::empty());
        *request.uri_mut() = uri.parse().unwrap();
        request
    }

    /// Runs `work` and returns the lines it logs through `filter`.
    fn logged(filter: &str, work: impl FnOnce()) -> Vec<String> {
        let output = Output::default();
        let writer = output.clone();
        let subscriber = subscriber(EnvFilter::new(filter), false, move || writer.clone());
        tracing::subscriber::with_default(subscriber, work);
        let output = output.0.lock().unwrap().clone();
        let output = String::from_utf8(output).unwrap();
        output.lines().map(str::to_owned).collect()
    }

    /// Requests `uri`, and returns the status and the lines logged through `filter`.
    fn send_with(filter: &str, uri: &str) -> (u16, Vec<String>) {
        let mut status = 0;
        let lines = logged(filter, || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            let response = runtime.block_on(router().handle(get(uri)));
            status = response.status().as_u16();
        });
        (status, lines)
    }

    /// Requests `uri` and returns its only line, after checking its level, path, and status.
    #[track_caller]
    fn assert_line(uri: &str, level: &str, path: &str, status: u16) -> String {
        let (answered, lines) = send_with("info", uri);
        assert_eq!(answered, status);
        let [line] = &lines[..] else {
            panic!("expected one line: {lines:#?}");
        };
        let request = format!(" {level} request{{method=GET path=\"{path}\"}}: ");
        assert!(line.contains(&request), "{line}");
        assert!(line.contains(&format!(" status={status} ")), "{line}");
        assert!(line.contains(" duration_ms="), "{line}");
        line.clone()
    }

    #[test]
    fn a_request_is_logged_with_its_route_and_without_its_query() {
        let (status, lines) = send_with("info", "/test/items/1?note=secret");
        assert_eq!(status, 200);
        assert_eq!(lines.len(), 2, "{lines:#?}");
        let span = "INFO request{method=GET path=\"/test/items/{id}\"}: ";
        assert!(lines[0].contains(span) && lines[0].contains("inside"));
        assert!(lines[1].contains(span) && lines[1].contains("status=200"));
        assert!(!lines.concat().contains("secret"));
    }

    /// Requests a page from 127.0.0.1 with an `X-Forwarded-For` header, and returns the
    /// client address in the log when the proxies in `trusted` are trusted. The page rewrites
    /// the request, as the runtime does to rerun a page.
    fn logged_client(trusted: &str, forwarded: &str) -> String {
        let lines = logged("info", || {
            let router = Router::builder()
                .route(rewritten)
                .route(item)
                .trusted_proxies(trusted_proxies(trusted).unwrap())
                .layer(RequestLogLayer)
                .build();
            let mut request = get("/test/rewrite");
            let peer = RemoteAddr("127.0.0.1:4000".parse().unwrap());
            request.extensions_mut().insert(peer);
            let headers = request.headers_mut();
            headers.insert("x-forwarded-for", forwarded.parse().unwrap());
            let runtime = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            runtime.block_on(router.handle(request));
        });
        let (_, client) = lines.last().unwrap().split_once("client_ip=").unwrap();
        client.split_once('}').unwrap().0.to_owned()
    }

    #[test]
    fn the_client_address_comes_from_trusted_proxies_only() {
        assert_eq!(logged_client("", "203.0.113.9"), "127.0.0.1");
        assert_eq!(logged_client("10.0.0.0/8", "203.0.113.9"), "127.0.0.1");

        let trusted = "127.0.0.1, 10.0.0.0/8";
        assert_eq!(logged_client(trusted, "203.0.113.9"), "203.0.113.9");
        // The client sent the first address itself; the proxies added the others.
        let forwarded = "198.51.100.1, 203.0.113.9, 10.0.0.2";
        assert_eq!(logged_client(trusted, forwarded), "203.0.113.9");
        assert_eq!(logged_client(trusted, "2001:db8::1"), "2001:db8::1");
    }

    #[test]
    fn an_unusable_proxy_is_reported() {
        for entry in ["proxy", "10.0.0.0/33", "10.0.0.0/", "10.0.0.0/+8"] {
            let error = trusted_proxies(&format!("127.0.0.1,{entry}")).unwrap_err();
            assert!(error.contains(&format!("`{entry}`")), "{error}");
        }
        assert!(trusted_proxies("::1, fd00::/8,").is_ok());
    }

    #[test]
    fn errors_that_are_not_failures_keep_their_status_and_level() {
        assert_line("/test/redirect-ok", "INFO", "/test/redirect-ok", 303);
        assert_line("/test/redirect-err", "INFO", "/test/redirect-err", 303);
        assert_line("/test/bad-request", "INFO", "/test/bad-request", 400);
        assert_line("/test/none?q=1", "INFO", "/test/none", 404);
    }

    #[test]
    fn a_failure_is_an_error_with_its_causes_but_not_the_row() {
        let line = assert_line("/test/failure", "ERROR", "/test/failure", 500);
        assert!(
            line.ends_with("error=saving failed: ERROR: duplicate key"),
            "{line}"
        );
        assert_line("/test/unavailable", "ERROR", "/test/unavailable", 503);
    }

    #[test]
    fn causes_are_listed_once_and_none_is_lost() {
        let timeout = Error::msg("timeout").context("timeout waiting for server");
        assert_eq!(describe(&timeout), "timeout waiting for server: timeout");

        let error = toasty::Error::driver_operation_failed(DuplicateName);
        assert_eq!(describe(&error.into()), "ERROR: duplicate key");
    }

    #[test]
    fn a_panic_is_an_error() {
        let line = assert_line("/test/panic", "ERROR", "/test/panic", 500);
        assert!(line.contains("request panicked"), "{line}");
    }

    #[test]
    fn a_dropped_request_is_cancelled_and_not_an_error() {
        let lines = logged("info", || {
            let router = router();
            let mut request = Box::pin(router.handle(get("/test/pending")));
            let mut context = Context::from_waker(Waker::noop());
            assert!(request.as_mut().poll(&mut context).is_pending());
        });
        assert_eq!(lines.len(), 1, "{lines:#?}");
        assert!(lines[0].contains(" INFO request{method=GET path=\"/test/pending\"}: "));
        assert!(lines[0].contains("request cancelled"));
    }

    #[test]
    fn a_rewritten_request_is_logged_once_at_info() {
        let (status, lines) = send_with("info", "/test/rewrite");
        assert_eq!(status, 200);
        let finished: Vec<_> = lines
            .iter()
            .filter(|line| line.contains("status="))
            .collect();
        assert_eq!(finished.len(), 1, "{lines:#?}");
        assert!(finished[0].contains("/test/items/{id}"));

        let (_, lines) = send_with("debug", "/test/rewrite");
        assert!(lines[0].contains("DEBUG") && lines[0].contains("rewrite to /test/items/2"));
    }

    #[test]
    fn a_filter_for_errors_still_names_the_request() {
        let (_, lines) = send_with("error", "/test/failure");
        assert_eq!(lines.len(), 1, "{lines:#?}");
        assert!(lines[0].contains("request{method=GET path=\"/test/failure\"}"));
        assert!(send_with("error", "/test/items/1").1.is_empty());
    }

    #[test]
    fn records_in_the_events_of_libraries_are_left_out() {
        let lines = logged("trace", || {
            debug!(target: "toasty::query", error = %DuplicateName, "query failed");
            tracing::trace!(target: "toasty::engine::exec", "final result: Sato");
        });
        assert_eq!(lines.len(), 1, "{lines:#?}");
        assert!(lines[0].ends_with("query failed error=ERROR: duplicate key"));
    }
}
