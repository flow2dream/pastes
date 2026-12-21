.PHONY: build run run-debug release distribution package package-dev test test-core test-native check permissions

build:
	./scripts/build.sh

run:
	./scripts/run.sh release

run-debug:
	./scripts/run.sh debug

# Never rebuild or replace the exact binary whose permission status we are checking.
permissions:
	@./scripts/check-permissions.sh

release:
	./scripts/build.sh release

distribution:
	./scripts/build.sh release production

package:
	./scripts/package-release.sh

package-dev:
	./scripts/package-development.sh

test: test-core test-native

test-core:
	cargo test --locked --all-targets

test-native: build
	cargo run --locked --bin pastes-finder -- --self-test
	./scripts/test-native.sh "build/Debug/Pastes Rust Debug.app"

check:
	cargo fmt --all -- --check
	cargo clippy --locked --all-targets -- -D warnings
