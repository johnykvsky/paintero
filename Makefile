# Installs for the current user by default. For everyone:
#   make build && sudo make install PREFIX=/usr/local
CARGO  ?= cargo
PREFIX ?= $(HOME)/.local
BIN := target/release/paintero
BINDIR  := $(DESTDIR)$(PREFIX)/bin
APPDIR  := $(DESTDIR)$(PREFIX)/share/applications
MIMEDIR := $(DESTDIR)$(PREFIX)/share/mime
HICOLOR := $(DESTDIR)$(PREFIX)/share/icons/hicolor

# Under sudo, HOME is root's: the default PREFIX would install into /root/.local.
define not_root_home
	@if [ "$$(id -u)" = 0 ] && [ "$(origin PREFIX)" = file ]; then \
		echo "as root, give PREFIX: sudo make $@ PREFIX=/usr/local (or run make $@ without sudo)"; exit 1; fi
endef

# Builds first, but never as root: that would leave root-owned files in target/.
define build_unless_root
	@if [ "$$(id -u)" != 0 ]; then $(MAKE) --no-print-directory build; \
	elif [ ! -x $(BIN) ]; then echo "$(BIN) not found: run 'make build' first, without sudo"; exit 1; fi
endef

# Tells the desktop about the change. Skipped for staged installs. An icon cache
# is only updated if there is one: a new one would hide icons added later.
define refresh
	@if [ -z "$(DESTDIR)" ]; then \
		update-mime-database "$(MIMEDIR)" 2>/dev/null; \
		update-desktop-database -q "$(APPDIR)" 2>/dev/null; \
		if [ -f "$(HICOLOR)/icon-theme.cache" ]; then gtk-update-icon-cache -qtf "$(HICOLOR)"; fi; \
		touch "$(HICOLOR)" 2>/dev/null; \
	fi; true
endef

.DEFAULT_GOAL := help
.PHONY: help run build install uninstall test lint fmt check clean

help: ## Show this list
	@awk -F ':.*## ' '/^[a-z]+:.*## / {printf "  make %-10s %s\n", $$1, $$2}' $(MAKEFILE_LIST)

run: ## Build and start the app (make run FILE=picture.png)
	$(CARGO) run --release -p paintero -- $(if $(FILE),"$(FILE)")

build: ## Build the optimised app
	$(CARGO) build --release --locked -p paintero

install: ## Build and install the app, menu entry, file type and icon
	$(not_root_home)
	$(build_unless_root)
	@# The app was called paintrust up to 0.0.6.
	rm -f "$(BINDIR)/paintrust" "$(APPDIR)/paintrust.desktop" "$(HICOLOR)/256x256/apps/paintrust.png"
	install -Dm755 $(BIN) "$(BINDIR)/paintero"
	install -Dm644 packaging/paintero.desktop "$(APPDIR)/paintero.desktop"
	sed -i 's|^Exec=paintero|Exec=$(PREFIX)/bin/paintero|' "$(APPDIR)/paintero.desktop"
	install -Dm644 packaging/paintero.xml "$(MIMEDIR)/packages/paintero.xml"
	install -Dm644 assets/icon-256.png "$(HICOLOR)/256x256/apps/paintero.png"
	$(refresh)

uninstall: ## Remove what install added
	$(not_root_home)
	rm -f "$(BINDIR)/paintero" "$(APPDIR)/paintero.desktop" "$(MIMEDIR)/packages/paintero.xml" "$(HICOLOR)/256x256/apps/paintero.png"
	$(refresh)

test: ## Run all tests
	$(CARGO) test --workspace --locked

lint: ## Check formatting and common mistakes
	$(CARGO) fmt --all --check
	$(CARGO) clippy --workspace --all-targets --locked -- -D warnings

fmt: ## Format the code
	$(CARGO) fmt --all

check: lint test ## What CI runs: do this before a push

clean: ## Delete build files (target/)
	$(CARGO) clean
