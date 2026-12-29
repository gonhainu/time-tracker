#!/usr/bin/env bash
# Gives each linked git worktree a PostgreSQL of its own. The main checkout keeps the
# defaults in compose.yaml and is never changed here. Run through the `db:*` mise tasks.
#
#   setup            Write this worktree's Compose project name and ports to its .env.
#   destroy          Delete this worktree's container and data.
#   prune [--force]  List what removed worktrees left behind, or delete it.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
git_dir=$(git rev-parse --absolute-git-dir)
common_dir=$(git rev-parse --path-format=absolute --git-common-dir)

hash() { printf '%s' "$1" | git hash-object --stdin | cut -c1-6; }

# Starts with this clone's hash, so that `prune` leaves the worktrees of other clones alone.
prefix="time-tracker-wt-$(hash "$common_dir")-"

# The Compose project of the worktree with the given name in `.git/worktrees`. The hash
# separates names that become the same in the characters Compose allows.
project_name() {
  printf '%s%s-%s\n' "$prefix" "$(printf '%s' "$1" | tr 'A-Z' 'a-z' | tr -c 'a-z0-9' '-')" "$(hash "$1")"
}

is_linked() { [ "$git_dir" != "$common_dir" ]; }

env_value() { sed -n "s/^$2=//p" "$1" | tail -n 1; }

# Prints the .env of every worktree, including the main checkout.
env_files() {
  git worktree list --porcelain | sed -n 's/^worktree //p' | while IFS= read -r path; do
    if [ -f "$path/.env" ]; then printf '%s\n' "$path/.env"; fi
  done
}

# Ports of worktrees that are not running count as taken too.
reserved_ports() {
  env_files | while IFS= read -r file; do
    env_value "$file" POSTGRES_PORT
    env_value "$file" PORT
  done
}

# Prints the first free port at or after the given one.
free_port() {
  local port=$1
  while grep -qx "$port" <<<"$reserved" || (exec 3<>"/dev/tcp/127.0.0.1/$port") 2>/dev/null; do
    port=$((port + 1))
  done
  echo "$port"
}

setup() {
  is_linked || return 0
  local project source offset postgres_port app_port
  project=$(project_name "$(basename "$git_dir")")
  source=.env.example
  if [ -f .env ]; then
    source=.env
    if [ "$(env_value .env COMPOSE_PROJECT_NAME)" = "$project" ]; then return 0; fi
  fi

  # Worktrees start looking at different ports, so two set up at once rarely pick the same.
  reserved=$(reserved_ports)
  offset=$((16#$(hash "$project") % 1000))
  postgres_port=$(free_port $((15432 + offset)))
  app_port=$(free_port $((13000 + offset)))

  temporary=$(mktemp .env.XXXXXX)
  # Not a local variable, because the trap runs after this function has returned.
  trap 'rm -f "$temporary"' EXIT
  {
    # awk also ends the last line, which .env.example leaves open.
    awk '!/^(COMPOSE_PROJECT_NAME|POSTGRES_PORT|PORT)=/' "$source" |
      sed -E "/^DATABASE_URL=/s#@([^:/@]+)(:[0-9]+)?/#@\1:$postgres_port/#"
    printf 'COMPOSE_PROJECT_NAME=%s\nPOSTGRES_PORT=%s\nPORT=%s\n' "$project" "$postgres_port" "$app_port"
  } >"$temporary"
  # Otherwise the application would silently use another checkout's database.
  if ! grep -q "^DATABASE_URL=.*:$postgres_port/" "$temporary"; then
    echo "Could not set the port in DATABASE_URL in $source. Write it as postgres://user:password@host:port/database." >&2
    exit 1
  fi
  mv "$temporary" .env
  echo "Wrote .env for this worktree: PostgreSQL on port $postgres_port, the application on port $app_port."
}

destroy() {
  if ! is_linked; then
    echo "This is the main checkout. Its database is only deleted by hand." >&2
    exit 1
  fi
  docker compose -p "$(project_name "$(basename "$git_dir")")" down --volumes
}

# Prints the Compose projects of worktrees that still exist. A locked worktree counts even
# when its directory is missing, because it may be on a disk that is not mounted.
active_projects() {
  local admin
  for admin in "$common_dir"/worktrees/*/; do
    [ -f "$admin/gitdir" ] || continue
    if [ -e "$admin/locked" ] || [ -e "$(cat "$admin/gitdir")" ]; then
      project_name "$(basename "$admin")"
    fi
  done
}

prune() {
  local label=com.docker.compose.project active projects project found=
  active=$(active_projects)
  projects=$({
    docker ps -a --format "{{.Label \"$label\"}}"
    docker volume ls --format "{{.Label \"$label\"}}"
  } | sort -u)

  for project in $projects; do
    case $project in "$prefix"*) ;; *) continue ;; esac
    if grep -qxF "$project" <<<"$active"; then continue; fi
    found=1
    echo "$project"
    if [ "${1:-}" = --force ]; then
      docker ps -aq --filter "label=$label=$project" | xargs -r docker rm -f >/dev/null
      docker volume ls -q --filter "label=$label=$project" | xargs -r docker volume rm >/dev/null
      docker network ls -q --filter "label=$label=$project" | xargs -r docker network rm >/dev/null
    fi
  done

  if [ -z "$found" ]; then
    echo "Removed worktrees left nothing behind."
  elif [ "${1:-}" = --force ]; then
    echo "Deleted the containers and data above."
  else
    echo "To delete the containers and data above, run: mise run db:prune --force"
  fi
}

case ${1:-} in
  setup | destroy) "$1" ;;
  prune) prune "${2:-}" ;;
  *) echo "Usage: $0 setup | destroy | prune [--force]" >&2; exit 2 ;;
esac
