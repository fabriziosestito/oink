# oink - gamebooks on e-ink

.PHONY: all build run test check fmt lint clean m5paper kobo-demo kobo-sim kobo-test kobo-lint kobo-build kobo-device docs docs-build docs-serve

all: build

build:
	cargo build --workspace

# Play the demo in the terminal. Pass flags with ARGS, e.g. make run ARGS="--seed 7"
run:
	cargo run -p oink-cli -- run examples/high-pass $(ARGS)

test:
	cargo test --workspace

check:
	cargo check --workspace

fmt:
	cargo fmt --all

lint:
	cargo clippy --workspace -- -D warnings

clean:
	cargo clean

# Documentation site (Docusaurus in website/). Pages come from docs/.
# Requires Node 20 or newer.
website/node_modules:
	cd website && npm install

docs: website/node_modules
	cd website && npm start

docs-build: website/node_modules
	cd website && npm run build

docs-serve: website/node_modules
	cd website && npm run serve

# Kobo player (players/kobo). A Cobalt app: it needs the Cobalt checkout
# beside this one, and the `kobo` command from that checkout.
#   make kobo-demo    pack the demo story into the app asset
#   make kobo-sim     run the browser simulator
#   make kobo-test    validate the screens
#   make kobo-build   build the static ARMv7 binary for the reader
#   make kobo-device  install it over Wi-Fi: make kobo-device DEVICE=<address>
kobo-demo:
	cargo run -p oink-cli -- pack examples/high-pass -o players/kobo/assets/high-pass.oink

kobo-sim: kobo-demo
	cd players/kobo && kobo dev

kobo-test: kobo-demo
	cd players/kobo && cargo test

kobo-lint: kobo-demo
	cd players/kobo && cargo fmt --check
	cd players/kobo && cargo clippy --all-targets -- -D warnings

kobo-build: kobo-demo
	cd players/kobo && cargo build --release --target armv7-unknown-linux-musleabihf

kobo-device: kobo-build
	@test -n "$(DEVICE)" || { echo "usage: make kobo-device DEVICE=<address>" >&2; exit 1; }
	kobo deploy --device $(DEVICE)

# M5Paper firmware player (planned as players/m5paper, built outside the workspace).
# Requires the espup toolchain: cargo install espup && espup install
m5paper:
	@echo "players/m5paper not created yet. See AGENTS.md."
