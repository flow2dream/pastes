.PHONY: build run release distribution package package-dev test test-core test-native check

build:
	./scripts/build.sh

run:
	./scripts/run.sh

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
	./scripts/test-native.sh "build/Debug/Pastes Dev.app"

check:
	cargo fmt --all -- --check
	cargo clippy --locked --all-targets -- -D warnings
