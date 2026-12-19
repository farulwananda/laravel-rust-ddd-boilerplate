#!/bin/sh
# Starts one process of the API: web, worker or scheduler. Configuration comes from the container environment
# (in compose, env_file loads .env next to docker-compose.yml).
set -e

case "$1" in
    web)
        # Only the web service migrates, so a deploy runs migrations once.
        if [ "${RUN_MIGRATIONS:-true}" = "true" ]; then
            ./app migrate --force
            ./app auth:sync-roles
        fi
        exec ./app
        ;;
    worker)
        shift
        exec ./app queue:work "$@"
        ;;
    scheduler)
        # A deploy can stop the previous scheduler mid-task; its without_overlapping lock would then skip that task
        # until the lock expires, so clear the locks (there is one scheduler) before starting.
        ./app schedule:clear-cache
        exec ./app schedule:work
        ;;
    *)
        exec "$@"
        ;;
esac
