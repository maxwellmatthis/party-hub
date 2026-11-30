#!/usr/bin/env bash

set -Eeuo pipefail

if [[ $# -ne 2 ]]; then
    echo "Usage: $0 <database-path> <migration-path>" >&2
    exit 2
fi

database_path=$1
migration_path=$2

if [[ ! -f "$database_path" || ! -r "$database_path" ]]; then
    echo "Error: database file does not exist or is not readable: $database_path" >&2
    exit 1
fi

if [[ ! -f "$migration_path" || ! -r "$migration_path" ]]; then
    echo "Error: migration file does not exist or is not readable: $migration_path" >&2
    exit 1
fi

if ! command -v sqlite3 >/dev/null 2>&1; then
    echo "Error: sqlite3 is required to apply migrations." >&2
    exit 1
fi

{
    printf 'BEGIN;\n'
    cat -- "$migration_path" && printf '\nCOMMIT;\n'
} | sqlite3 -bail "$database_path"

printf 'Applied migration %s to %s.\n' "$migration_path" "$database_path"
