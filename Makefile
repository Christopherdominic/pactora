# Pactora developer commands. Run `make help` for the list.
#
# The backend and sqlx-cli read configuration from the repo-root `.env`
# (created by `make setup`), so nothing here needs to export secrets.

.DEFAULT_GOAL := help
SHELL := /bin/bash

FRONTEND_PORT ?= 3000
# Soroban contract builds need stellar-cli >= 25.2.0. Point this at a newer
# binary if your default `stellar` is older.
STELLAR ?= stellar

.PHONY: help setup \
        db-up db-down db-reset db-migrate db-psql \
        backend-run backend-test backend-lint \
        contract-test contract-build contract-lint \
        frontend-install frontend-dev frontend-build frontend-lint \
        test lint check

help: ## Show this help
	@grep -E '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-18s\033[0m %s\n", $$1, $$2}'

# --- Setup --------------------------------------------------------------------

setup: ## Create .env files from the template and install frontend deps
	@test -f .env || (cp .env.example .env && echo "Created .env from .env.example")
	@test -f frontend/.env.local || (grep '^NEXT_PUBLIC_' .env > frontend/.env.local && echo "Created frontend/.env.local")
	cd frontend && npm ci

# --- Database -----------------------------------------------------------------

db-up: ## Start PostgreSQL in Docker and wait until healthy
	docker compose up -d --wait postgres

db-down: ## Stop PostgreSQL (data is kept)
	docker compose down

db-reset: ## Stop PostgreSQL and DELETE its data volume
	docker compose down -v

db-migrate: ## Apply migrations with sqlx-cli (the API also applies them on startup)
	sqlx migrate run --source backend/migrations

db-psql: ## Open a psql shell inside the database container
	docker compose exec postgres psql -U $${POSTGRES_USER:-pactora} -d $${POSTGRES_DB:-pactora}

# --- Backend (Rust / Axum) ----------------------------------------------------

backend-run: ## Run the API on BACKEND_PORT (default 8080)
	cd backend && cargo run

backend-test: ## Unit + integration tests (needs `make db-up`)
	cd backend && cargo test

backend-lint: ## rustfmt check + clippy with warnings as errors
	cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings

# --- Smart contracts (Soroban) ------------------------------------------------

contract-test: ## Run escrow contract unit tests
	cd contracts && cargo test

contract-build: ## Build the escrow WASM (needs stellar-cli >= 25.2.0; override with STELLAR=)
	cd contracts && $(STELLAR) contract build

contract-lint: ## rustfmt check + clippy for contracts
	cd contracts && cargo fmt --check && cargo clippy --all-targets -- -D warnings

# --- Frontend (Next.js) -------------------------------------------------------

frontend-install: ## Install frontend dependencies
	cd frontend && npm ci

frontend-dev: ## Run the Next.js dev server (FRONTEND_PORT, default 3000)
	cd frontend && npx next dev -p $(FRONTEND_PORT)

frontend-build: ## Production build of the frontend
	cd frontend && npm run build

frontend-lint: ## ESLint + Prettier check + TypeScript
	cd frontend && npm run lint && npm run format:check && npm run typecheck

# --- Aggregates ---------------------------------------------------------------

test: contract-test backend-test ## Run all automated tests

lint: contract-lint backend-lint frontend-lint ## Run all linters and type checks

check: lint test frontend-build ## Everything CI should run
