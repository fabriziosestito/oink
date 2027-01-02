# oink - gamebooks on e-ink

.PHONY: all build run test check fmt lint clean kobo-demo kobo-sim kobo-test kobo-lint kobo-package kobo-install 3ds 3ds-game 3ds-demo 3ds-art 3ds-logo 3ds-dice 3ds-marks 3ds-paper 3ds-fonts 3ds-fetch 3ds-release 3ds-lint 3ds-test 3ds-copy tauri tauri-test tauri-lint tauri-package tauri-appimage tauri-appimage-test cli-static cli-static-test docs docs-build docs-serve pr-check

all: build

build:
	cargo build --workspace

# Play the demo in the terminal. Pass flags with ARGS, e.g. make run ARGS="--seed 7"
run:
	cargo run -p oink-cli -- run examples/high-pass $(ARGS)

# The second run builds the libraries without their extra features, like a
# player that leaves them out.
test:
	cargo test --workspace
	cargo test -p oink-core -p oink-bundle -p oink-ui

check:
	cargo check --workspace

fmt:
	cargo fmt --all

lint:
	cargo clippy --workspace -- -D warnings
	cargo clippy -p oink-core -p oink-bundle -p oink-ui --all-targets -- -D warnings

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

# Nintendo 3DS player (players/3ds). A homebrew application, its own
# workspace. The build uses a local devkitPro install (devkitARM) through
# cargo-3ds, the Rust nightly toolchain, and the rust-src component (the 3DS
# target ships no prebuilt std, so cargo-3ds compiles it with -Z build-std).
# Install devkitPro and set DEVKITPRO and DEVKITARM before you build. See
# https://devkitpro.org/wiki/Getting_Started and players/3ds/README.md.
#   make 3ds                  build the .3dsx
#   make 3ds-release          build the release .3dsx
#   make 3ds-game [GAME=dir]  pack a game (the demo by default) into the
#                             player romfs, with its art
#   make 3ds-demo             pack the demo story into the player romfs
#   make 3ds-art              convert the demo art to romfs textures
#   make 3ds-logo             convert the mascot logo to a romfs texture
#   make 3ds-dice             convert the dice photos to tex3ds textures
#   make 3ds-marks            convert the line marks to tex3ds textures
#   make 3ds-paper            convert the paper photo to a page texture
#   make 3ds-fonts            convert the Oink serif to bitmap fonts
#   make 3ds-fetch            download the crate dependencies
#   make 3ds-lint             formatting and clippy
#   make 3ds-test             compile the tests (run needs 3dslink)
#   make 3ds-copy SD=<mount>  copy the release .3dsx and .smdh to an SD card

# The game a build embeds as its built-in title. One build is one game:
# this is the whole game choice of the build, and the player lists it
# first in the library.
GAME ?= examples/high-pass

# The profile `3ds-copy` reads. The release build is the one to play, and
# `PROFILE=debug` copies the debug artifacts instead.
PROFILE ?= release

# The textures that a fresh checkout does not have. Existing art stays, so a
# game packed with `3ds-game` is not replaced.
ROMFS_3DS := players/3ds/romfs
ASSETS_3DS := $(ROMFS_3DS)/art/index.txt $(ROMFS_3DS)/logo.t3x $(ROMFS_3DS)/dice/d6_6.t3x $(ROMFS_3DS)/marks/die.t3x $(ROMFS_3DS)/page.t3x $(ROMFS_3DS)/fonts/literata-15.bcfnt

$(ROMFS_3DS)/art/index.txt:
	$(MAKE) 3ds-game

$(ROMFS_3DS)/logo.t3x:
	$(MAKE) 3ds-logo

$(ROMFS_3DS)/dice/d6_6.t3x:
	$(MAKE) 3ds-dice

$(ROMFS_3DS)/marks/die.t3x:
	$(MAKE) 3ds-marks

$(ROMFS_3DS)/page.t3x:
	$(MAKE) 3ds-paper

$(ROMFS_3DS)/fonts/literata-15.bcfnt:
	$(MAKE) 3ds-fonts

3ds: $(ASSETS_3DS)
	cd players/3ds && cargo 3ds build $(ARGS)
	sh players/3ds/scripts/pack3ds.sh debug

# Packs one game into the player romfs and converts its pictures. The
# archive travels without the pictures (the console would parse them for
# nothing at every start), and the art script turns them into romfs
# textures beside the story.
3ds-game:
	cargo run -p oink-cli -- pack $(GAME) --no-images -o players/3ds/romfs/game.oink
	sh players/3ds/scripts/art.sh $(GAME) players/3ds/romfs/art

# The demo game as the built-in story.
3ds-demo:
	$(MAKE) 3ds-game GAME=examples/high-pass

# Converts the demo art to tex3ds textures, which the player imports whole
# instead of decoding PNGs on the console. tex3ds ships with devkitPro and
# must be on the PATH.
3ds-art:
	sh players/3ds/scripts/art.sh

# Converts the mascot logo to the tex3ds texture the splash imports at
# startup. tex3ds ships with devkitPro and must be on the PATH.
3ds-logo:
	sh players/3ds/scripts/logo.sh

# Converts the dice face photos to tex3ds textures, which the overlay loads
# from the romfs. tex3ds ships with devkitPro and must be on the PATH.
3ds-dice:
	sh players/3ds/scripts/dice.sh

# Converts the marks of the check, fight, and notice lines to tex3ds
# textures, which the reading page loads from the romfs.
3ds-marks:
	sh players/3ds/scripts/marks.sh

# Converts the shared paper photo to the page background texture, which the
# reading and touch pages draw under the text.
3ds-paper:
	sh players/3ds/scripts/paper.sh

# Converts the shared Oink serif to bitmap fonts, which the reading and
# touch pages load from the romfs.
3ds-fonts:
	sh players/3ds/scripts/fonts.sh

3ds-fetch:
	cd players/3ds && cargo fetch

3ds-release: $(ASSETS_3DS)
	cd players/3ds && cargo 3ds build --release
	sh players/3ds/scripts/pack3ds.sh release

3ds-lint:
	cd players/3ds && cargo fmt --check && cargo 3ds clippy -- -D warnings

3ds-test:
	cd players/3ds && cargo 3ds test --no-run

# Copies the .3dsx and its .smdh to the SD card, into the folder the
# Homebrew Launcher reads.
3ds-copy:
	@test -n "$(SD)" || { echo "usage: make 3ds-copy SD=/run/media/$$USER/<card>" >&2; exit 1; }
	cp players/3ds/target/armv6k-nintendo-3ds/$(PROFILE)/oink-3ds.3dsx $(SD)/3ds/
	cp players/3ds/target/armv6k-nintendo-3ds/$(PROFILE)/oink-3ds.smdh $(SD)/3ds/

# Player for computers (players/tauri). A Tauri application and its own
# workspace. On Linux it needs the WebKitGTK packages, see docs/desktop.md.
#   make tauri          run the player
#   make tauri-test     run the tests
#   make tauri-lint     formatting and clippy
#   make tauri-package  build the installers, with the Tauri CLI
#   make tauri-appimage       build a Linux AppImage with its own glibc, needs Docker
#   make tauri-appimage-test  start that AppImage on an old Ubuntu, needs Docker
tauri:
	cd players/tauri && cargo run

tauri-test:
	cd players/tauri && cargo test

tauri-lint:
	cd players/tauri && cargo fmt --check
	cd players/tauri && cargo clippy --all-targets -- -D warnings

tauri-package:
	cd players/tauri && cargo tauri build

ARCH_IMAGE := ghcr.io/pkgforge-dev/archlinux@sha256:e10cafa19eee3d416be0ee4a23bf5d921736cfdd442af1aa1809dfa8290902af
UBUNTU_IMAGE := ubuntu:20.04@sha256:8feb4d8ca5354def3d8fce243717141ce31e2c428701f6682bd2fafe15388214

tauri-appimage:
	docker run --rm -v "$(CURDIR)":/oink $(ARCH_IMAGE) sh /oink/players/tauri/scripts/build-appimage.sh

# WebKit starts its own sandbox, which the default seccomp profile blocks.
tauri-appimage-test:
	docker run --rm --security-opt seccomp=unconfined \
		--mount type=bind,src="$(CURDIR)/target/appimage/oink-$$(uname -m | sed s/arm64/aarch64/).AppImage",dst=/oink.AppImage,readonly \
		--mount type=bind,src="$(CURDIR)/players/tauri/scripts/test-appimage.sh",dst=/test.sh,readonly \
		$(UBUNTU_IMAGE) sh /test.sh

# Static Linux binary of the terminal player. ARCH is x86_64 or aarch64.
ARCH ?= $(shell uname -m | sed s/arm64/aarch64/)
MUSL_TARGET := $(ARCH)-unknown-linux-musl
DEBIAN_IMAGE := debian:11@sha256:6f519a81440354a85eb592c5f32109ab80605f6b892455983a6f618bf87fabe9
ALPINE_IMAGE := alpine:3.22@sha256:49340b346798875b5592e5d420241f2f9cfba5f47e62ebb1446a1b34734e898f

cli-static:
	rustup target add $(MUSL_TARGET)
	RUSTFLAGS="-C linker=rust-lld" cargo build --release --locked -p oink-cli --target $(MUSL_TARGET)

cli-static-test:
	for image in $(DEBIAN_IMAGE) $(ALPINE_IMAGE); do \
		docker run --rm --platform linux/$(ARCH) \
			--mount type=bind,src="$(CURDIR)/target/$(MUSL_TARGET)/release/oink",dst=/oink,readonly \
			--mount type=bind,src="$(CURDIR)/examples/high-pass",dst=/game,readonly \
			$$image /oink run /game --seed 7 --choices 1,1,1,1,1,1,1 || exit 1; \
	done

# Fails when a pull request has no assignee or no label. CI runs it too.
pr-check:
	@test -n "$(PR)" || { echo "usage: make pr-check PR=<number>" >&2; exit 1; }
	@missing=$$(gh pr view "$(PR)" --json assignees,labels --jq '[(select(.assignees == []) | "--add-assignee @me"), (select(.labels == []) | "--add-label <label>")] | join(" ")') || exit 1; \
	test -z "$$missing" || { echo "Pull request $(PR) needs an assignee and at least one label. Run: gh issue edit $(PR) $$missing" >&2; echo "To see the labels, run: gh label list" >&2; exit 1; }
