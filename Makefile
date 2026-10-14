.DEFAULT_GOAL := help
.PHONY: help build fmt lint test check preview headless hooks

help: ## Show this help
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-8s\033[0m %s\n", $$1, $$2}'

build: ## Build all crates
	cargo build --workspace

fmt: ## Format all crates
	cargo fmt --all

lint: ## Check formatting and run clippy
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings
	cargo clippy --workspace --all-targets --all-features -- -D warnings

test: ## Run the test suite
	cargo test --workspace --all-features

check: lint test ## Run every quality gate

preview: ## Run the viewer in a window with the dev control socket
	cargo run -p procscape --features dev

headless: ## Run the viewer offscreen (1600x900) with the dev control socket
	cargo run -p procscape --features dev -- --headless 1600x900

hooks: ## Run make lint before every commit in this clone
	git config core.hooksPath .githooks
