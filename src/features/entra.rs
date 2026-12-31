//! Sign-in with Microsoft Entra ID, by the authorization code flow of OpenID Connect.
//!
//! This only finds out who somebody is. [`Member::for_entra_user`](super::member::Member)
//! turns them into a member, and [`session`](super::session) keeps them signed in.

use openidconnect::{
    AdditionalClaims, AuthenticationFlow, AuthorizationCode, Client, ClientId, ClientSecret,
    CsrfToken, EmptyExtraTokenFields, EndpointMaybeSet, EndpointNotSet, EndpointSet, IdTokenFields,
    IssuerUrl, Nonce, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, RequestTokenError, Scope,
    StandardErrorResponse, StandardTokenResponse, TokenResponse,
    core::{
        CoreAuthDisplay, CoreAuthPrompt, CoreErrorResponseType, CoreGenderClaim, CoreJsonWebKey,
        CoreJweContentEncryptionAlgorithm, CoreJwsSigningAlgorithm, CoreProviderMetadata,
        CoreResponseType, CoreRevocableToken, CoreRevocationErrorResponse,
        CoreTokenIntrospectionResponse, CoreTokenType,
    },
    reqwest,
};
use serde::{Deserialize, Serialize};
use topcoat::context::{Cx, try_context};

/// Where Microsoft serves sign-in for tenants outside national clouds.
const AUTHORITY: &str = "https://login.microsoftonline.com";

/// The application's registration in a Microsoft Entra ID tenant.
///
/// It has no `Debug`, so that the client secret is not printed by mistake.
pub struct Entra {
    issuer: IssuerUrl,
    client_id: ClientId,
    client_secret: ClientSecret,
    redirect_url: RedirectUrl,
    http: reqwest::Client,
}

/// What to remember between leaving for Microsoft and coming back. Keep it from everyone but
/// the browser that is signing in.
#[derive(Serialize, Deserialize)]
pub struct Attempt {
    state: CsrfToken,
    nonce: Nonce,
    verifier: PkceCodeVerifier,
}

/// Somebody who proved to Microsoft who they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntraUser {
    /// The id of the user in the tenant, which stays when the name or the address changes.
    pub oid: String,
    pub name: String,
}

/// The claims that Entra ID adds to the standard ones.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct EntraClaims {
    oid: String,
}

impl AdditionalClaims for EntraClaims {}

type EntraTokenResponse = StandardTokenResponse<
    IdTokenFields<
        EntraClaims,
        EmptyExtraTokenFields,
        CoreGenderClaim,
        CoreJweContentEncryptionAlgorithm,
        CoreJwsSigningAlgorithm,
    >,
    CoreTokenType,
>;

/// `CoreClient` with [`EntraClaims`] in the ID token.
type EntraClient = Client<
    EntraClaims,
    CoreAuthDisplay,
    CoreGenderClaim,
    CoreJweContentEncryptionAlgorithm,
    CoreJsonWebKey,
    CoreAuthPrompt,
    StandardErrorResponse<CoreErrorResponseType>,
    EntraTokenResponse,
    CoreTokenIntrospectionResponse,
    CoreRevocableToken,
    CoreRevocationErrorResponse,
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

impl Entra {
    /// Reads the registration from the `ENTRA_*` environment variables. Returns `None` if none
    /// is set. The error says which one is missing or unusable, without its value.
    pub fn from_env() -> Result<Option<Self>, String> {
        Self::from_variables(|name| std::env::var(name).ok())
    }

    fn from_variables(variable: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, String> {
        let variable = |name| variable(name).filter(|value| !value.trim().is_empty());
        let required = [
            "ENTRA_TENANT_ID",
            "ENTRA_CLIENT_ID",
            "ENTRA_CLIENT_SECRET",
            "ENTRA_REDIRECT_URL",
        ];
        let values = required.map(variable);
        if values.iter().all(Option::is_none) {
            return Ok(None);
        }
        // With only some of them, falling back to picking a member would let anyone in.
        let missing: Vec<_> = required
            .iter()
            .zip(&values)
            .filter(|(_, value)| value.is_none())
            .map(|(name, _)| *name)
            .collect();
        let [
            Some(tenant),
            Some(client_id),
            Some(client_secret),
            Some(redirect_url),
        ] = values
        else {
            return Err(format!("{} must be set too", missing.join(", ")));
        };

        let authority = variable("ENTRA_AUTHORITY").unwrap_or_else(|| AUTHORITY.to_owned());
        let issuer = format!("{}/{tenant}/v2.0", authority.trim_end_matches('/'));
        Ok(Some(Self {
            issuer: IssuerUrl::new(issuer)
                .map_err(|_| "ENTRA_AUTHORITY or ENTRA_TENANT_ID is not usable in a URL")?,
            client_id: ClientId::new(client_id),
            client_secret: ClientSecret::new(client_secret),
            redirect_url: RedirectUrl::new(redirect_url)
                .map_err(|_| "ENTRA_REDIRECT_URL is not a URL")?,
            // The addresses to call come from Microsoft's metadata. Following redirects from
            // them could send the client secret elsewhere.
            http: reqwest::ClientBuilder::new()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(std::time::Duration::from_secs(15))
                .build()
                .map_err(|error| error.to_string())?,
        }))
    }

    /// Returns the registration, or `None` if the application runs without one.
    pub fn get(cx: &Cx) -> Option<&Self> {
        try_context::<Option<Self>>(cx)?.as_ref()
    }

    /// Whether the browser comes back over HTTPS.
    pub fn returns_over_https(&self) -> bool {
        self.redirect_url.url().scheme() == "https"
    }

    /// Starts a sign-in. Returns the address at Microsoft to send the browser to.
    pub async fn begin(&self) -> Result<(String, Attempt), String> {
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let (url, state, nonce) = self
            .client()
            .await?
            .authorize_url(
                AuthenticationFlow::<CoreResponseType>::AuthorizationCode,
                CsrfToken::new_random,
                Nonce::new_random,
            )
            // `openid` is always requested. This one adds the name.
            .add_scope(Scope::new("profile".to_owned()))
            // Otherwise Microsoft signs the last user in again without asking, so nobody
            // could change to another account after signing out here.
            .add_prompt(CoreAuthPrompt::SelectAccount)
            .set_pkce_challenge(challenge)
            .url();
        let attempt = Attempt {
            state,
            nonce,
            verifier,
        };
        Ok((url.into(), attempt))
    }

    /// Finishes a sign-in with the code that the browser brought back. The error is for the
    /// log. It leaves out Microsoft's description, which quotes ids of the registration.
    pub async fn finish(&self, attempt: Attempt, code: String) -> Result<EntraUser, String> {
        let client = self.client().await?;
        let response = client
            .exchange_code(AuthorizationCode::new(code))
            .map_err(|error| error.to_string())?
            .set_pkce_verifier(attempt.verifier)
            .request_async(&self.http)
            .await
            .map_err(|error| match error {
                RequestTokenError::ServerResponse(response) => format!(
                    "Microsoft refused the code: {} {}",
                    response.error().as_ref(),
                    response
                        .error_description()
                        .and_then(|text| error_code(text))
                        .unwrap_or_default(),
                ),
                other => format!("could not exchange the code: {other}"),
            })?;

        // Verifies the signature, the issuer, the audience, the expiry, and the nonce.
        let claims = response
            .id_token()
            .ok_or("Microsoft returned no ID token")?
            .claims(&client.id_token_verifier(), &attempt.nonce)
            .map_err(|error| format!("the ID token is not valid: {error}"))?;
        Ok(EntraUser {
            oid: claims.additional_claims().oid.clone(),
            name: claims
                .name()
                .and_then(|name| name.get(None))
                .map(|name| name.as_str().to_owned())
                .unwrap_or_default(),
        })
    }

    /// Reads Microsoft's addresses and current signing keys. This happens for every sign-in,
    /// because the keys change without notice.
    async fn client(&self) -> Result<EntraClient, String> {
        let metadata = CoreProviderMetadata::discover_async(self.issuer.clone(), &self.http)
            .await
            .map_err(|error| format!("could not read the metadata of the tenant: {error}"))?;
        Ok(EntraClient::from_provider_metadata(
            metadata,
            self.client_id.clone(),
            Some(self.client_secret.clone()),
        )
        .set_redirect_uri(self.redirect_url.clone()))
    }
}

impl Attempt {
    /// Whether `state`, which came back with the browser, belongs to this attempt.
    pub fn started_with(&self, state: &str) -> bool {
        self.state.secret() == state
    }
}

/// Finds Microsoft's code for an error, such as `AADSTS7000215`, in its description.
pub fn error_code(description: &str) -> Option<&str> {
    let start = description.find("AADSTS")?;
    let code = &description[start..];
    let digits = code["AADSTS".len()..]
        .find(|c: char| !c.is_ascii_digit())
        .map_or(code.len(), |end| end + "AADSTS".len());
    Some(&code[..digits])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(variables: &[(&str, &str)]) -> Result<Option<Entra>, String> {
        Entra::from_variables(|name| {
            variables
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        })
    }

    const COMPLETE: [(&str, &str); 4] = [
        ("ENTRA_TENANT_ID", "tenant"),
        ("ENTRA_CLIENT_ID", "client"),
        ("ENTRA_CLIENT_SECRET", "hidden"),
        ("ENTRA_REDIRECT_URL", "http://localhost:3000/auth/callback"),
    ];

    #[test]
    fn is_off_without_any_variable() {
        assert!(read(&[]).unwrap().is_none());
        assert!(read(&[("ENTRA_CLIENT_SECRET", " ")]).unwrap().is_none());
    }

    #[test]
    fn reads_a_complete_registration() {
        let entra = read(&COMPLETE).unwrap().unwrap();
        assert_eq!(
            entra.issuer.as_str(),
            "https://login.microsoftonline.com/tenant/v2.0"
        );
        assert!(!entra.returns_over_https());
    }

    #[test]
    fn names_what_is_missing_without_the_other_values() {
        let error = read(&COMPLETE[1..]).err().unwrap();
        assert_eq!(error, "ENTRA_TENANT_ID must be set too");
        let error = read(&COMPLETE[2..3]).err().unwrap();
        assert!(error.contains("ENTRA_CLIENT_ID") && !error.contains("hidden"));
    }

    #[test]
    fn finds_only_the_code_in_a_description() {
        let text = "AADSTS7000215: Invalid client secret provided for app 'some-id'.";
        assert_eq!(error_code(text), Some("AADSTS7000215"));
        assert_eq!(error_code("AADSTS50011"), Some("AADSTS50011"));
        assert_eq!(error_code("something else"), None);
    }
}
