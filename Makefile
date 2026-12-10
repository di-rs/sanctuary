PREFIX ?= $(HOME)/.local
INSTALL_TARGET_DIR ?= $(CURDIR)/target
INSTALL_TARGET ?= $(shell rustc -vV | sed -n 's/^host: //p')

RUST_TOOLS := biggie parsu kara shish cli-testing

.PHONY: install-local install-rust install-python install-cli-testing
install-local:
	UV_TOOL_BIN_DIR="$(PREFIX)/bin" uv tool install --python 3.15 --force "$(CURDIR)/tools/sanctuary-dev"

install-cli-testing: RUST_TOOLS := cli-testing
install-rust install-cli-testing:
	cargo build --target "$(INSTALL_TARGET)" --target-dir "$(INSTALL_TARGET_DIR)" --locked --release $(addprefix -p ,$(RUST_TOOLS))
	install -d "$(PREFIX)/bin"
	for tool in $(RUST_TOOLS); do install -m 755 "$(INSTALL_TARGET_DIR)/$(INSTALL_TARGET)/release/$$tool" "$(PREFIX)/bin/" || exit; done

install-python:
	UV_TOOL_BIN_DIR="$(PREFIX)/bin" uv tool install --python 3.15 --force "$(CURDIR)/tools/cli-check"
	UV_TOOL_BIN_DIR="$(PREFIX)/bin" uv tool install --python 3.15 --force --with "$(CURDIR)/tools/cli-check" "$(CURDIR)/tools/cli-bench"
	UV_TOOL_BIN_DIR="$(PREFIX)/bin" uv tool install --python 3.15 --force "$(CURDIR)/tools/local-dev"
	UV_TOOL_BIN_DIR="$(PREFIX)/bin" uv tool install --python 3.15 --force --with "$(CURDIR)/tools/cli-check" --with "$(CURDIR)/tools/local-dev" "$(CURDIR)/tools/cli-record"

LINUX_PLATFORM ?= $(DOCKER_DEFAULT_PLATFORM)

.PHONY: verify-linux verify-local-docker verify-boxie
verify-local-docker:
	@set -e; endpoint="$${DOCKER_HOST:-}"; \
		if test -n "$${DOCKER_CONTEXT:-}" || test -z "$$endpoint"; then \
			endpoint=$$(docker context inspect --format '{{.Endpoints.docker.Host}}'); \
		fi; \
		case "$$endpoint" in unix://*) ;; *) echo "Select a local Docker Engine (Unix socket), got $$endpoint" >&2; exit 1 ;; esac
	docker info --format 'Docker {{.ServerVersion}} · {{.OSType}}/{{.Architecture}}'

verify-linux: verify-local-docker
	@echo "Linux verification platform: $(if $(LINUX_PLATFORM),$(LINUX_PLATFORM),Docker engine native)"
	docker build --builder "$$(docker context show)" $(if $(LINUX_PLATFORM),--platform "$(LINUX_PLATFORM)") --progress plain --target verify-linux --file tools/cli-playground/dev/Dockerfile .

verify-boxie:
	bash tools/cli-check/verify-boxie.sh

.PHONY: verify-linux-vm
verify-linux-vm:
	bash tools/cli-check/linux-vm/verify.sh $(LINUX_CARGO_ARGS)
