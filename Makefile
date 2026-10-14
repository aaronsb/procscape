.DEFAULT_GOAL := help
.PHONY: help build fmt lint test check

help: ## Show this help
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-8s\033[0m %s\n", $$1, $$2}'

build: ## Build all crates
	cargo build --workspace

fmt: ## Format all crates
	cargo fmt --all

lint: ## Check formatting and run clippy
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings

test: ## Run the test suite
	cargo test --workspace

check: lint test ## Run every quality gate
