# oink - gamebooks on e-ink

.PHONY: all build run test check fmt lint clean m5paper kobo-demo kobo-sim kobo-test kobo-lint kobo-package kobo-install 3ds 3ds-image 3ds-demo 3ds-fetch 3ds-release 3ds-lint 3ds-test 3ds-copy docs docs-build docs-serve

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
#   make kobo-demo     pack the demo story into the app asset
#   make kobo-sim      run the browser simulator
#   make kobo-test     validate the screens
#   make kobo-lint     formatting and clippy for the player
#   make kobo-package  build KoboRoot.tgz with Cobalt and the player inside
#   make kobo-install  build it and copy it to the reader:
#                      make kobo-install VOLUME=/run/media/$USER/KOBOeReader
kobo-demo:
	cargo run -p oink-cli -- pack examples/high-pass -o players/kobo/assets/high-pass.oink

kobo-sim: kobo-demo
	cd players/kobo && kobo dev

kobo-test: kobo-demo
	cd players/kobo && cargo test

kobo-lint: kobo-demo
	cd players/kobo && cargo fmt --check
	cd players/kobo && cargo clippy --all-targets -- -D warnings

kobo-package: kobo-demo
	players/kobo/scripts/build-package.sh $(COBALT_DIR)

kobo-install: kobo-demo
	@test -n "$(VOLUME)" || { echo "usage: make kobo-install VOLUME=/run/media/$$USER/KOBOeReader" >&2; exit 1; }
	players/kobo/scripts/build-package.sh $(COBALT_DIR)
	players/kobo/scripts/install-package.sh target/kobo/KoboRoot.tgz $(VOLUME)

# Nintendo 3DS player (players/3ds). The documented build is local: devkitPro
# in /opt/devkitpro, the nightly toolchain, and cargo-3ds. With PODMAN=1 the
# same commands run in the oink-3ds container instead, built from the local
# (gitignored) players/3ds/Containerfile, which pins devkitpro/devkitarm by
# digest. Routine container builds run with --network=none; only the image
# build, `make 3ds-fetch`, and the first build touch the network, because
# build-std compiles std from source and std has its own crate dependencies
# that resolve into the ephemeral container layer on every run.
#   make 3ds-image            build the oink-3ds image (network, once)
#   make 3ds-fetch PODMAN=1   download the crate dependencies (network)
#   make 3ds PODMAN=1 NET=1   first build: it warms the std dependencies
#   make 3ds PODMAN=1         routine builds, offline
#   make 3ds                  build the .3dsx with the local toolchain
ifeq ($(PODMAN),1)
PODMAN_NET := --network=none
ifeq ($(NET),1)
PODMAN_NET :=
endif
PODMAN_RUN := podman run --rm --userns=keep-id -v $(CURDIR):/project \
  -w /project/players/3ds -v oink-3ds-cargo:/cargo-registry \
  -e CARGO_HOME=/cargo-registry
endif

3ds:
ifeq ($(PODMAN),1)
	$(PODMAN_RUN) $(PODMAN_NET) oink-3ds cargo 3ds build $(ARGS)
else
	cd players/3ds && cargo 3ds build $(ARGS)
endif

3ds-image:
	podman build -t oink-3ds players/3ds

# Packs the demo story into the romfs archive the player embeds.
3ds-demo:
	cargo run -p oink-cli -- pack examples/high-pass -o players/3ds/romfs/high-pass.oink

3ds-fetch:
ifeq ($(PODMAN),1)
	$(PODMAN_RUN) oink-3ds cargo fetch
else
	cd players/3ds && cargo fetch
endif

3ds-release:
ifeq ($(PODMAN),1)
	$(PODMAN_RUN) $(PODMAN_NET) oink-3ds cargo 3ds build --release
else
	cd players/3ds && cargo 3ds build --release
endif

3ds-lint:
ifeq ($(PODMAN),1)
	$(PODMAN_RUN) $(PODMAN_NET) oink-3ds sh -c 'cargo fmt --check && cargo 3ds clippy -- -D warnings'
else
	cd players/3ds && cargo fmt --check && cargo 3ds clippy -- -D warnings
endif

3ds-test:
ifeq ($(PODMAN),1)
	$(PODMAN_RUN) $(PODMAN_NET) oink-3ds cargo 3ds test --no-run
else
	cd players/3ds && cargo 3ds test --no-run
endif

# Copies the .3dsx and its .smdh to the SD card, into the folder the
# Homebrew Launcher reads.
3ds-copy:
	@test -n "$(SD)" || { echo "usage: make 3ds-copy SD=/run/media/$$USER/<card>" >&2; exit 1; }
	cp players/3ds/target/armv6k-nintendo-3ds/debug/oink-3ds.3dsx $(SD)/3ds/
	cp players/3ds/target/armv6k-nintendo-3ds/debug/oink-3ds.smdh $(SD)/3ds/

# M5Paper firmware player (planned as players/m5paper, built outside the workspace).
# Requires the espup toolchain: cargo install espup && espup install
m5paper:
	@echo "players/m5paper not created yet. See AGENTS.md."
