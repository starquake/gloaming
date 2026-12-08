# Gloaming development container.
#
# Fedora 45 matches the machine the golden pictures were rendered on
# (cairo 1.18.6), which the stage B tests depend on.
FROM registry.fedoraproject.org/fedora:45

# rustup (Rust itself comes from rust-toolchain.toml below), a C toolchain for
# -sys crates, cairo/GTK4/libadwaita headers, GL drivers so GSK can render on
# the GPU, and fonts so text shows up.
RUN dnf install -y --setopt=install_weak_deps=False \
        rustup gcc pkgconf-pkg-config git sudo \
        cairo-devel gtk4-devel libadwaita-devel \
        mesa-dri-drivers mesa-vulkan-drivers \
        adwaita-sans-fonts adwaita-icon-theme \
    && dnf clean all

# The end-to-end tests (e2e/, docs/e2e.md): a private session bus
# (dbus-run-session), a headless Mutter whose remote-desktop interface sends
# the pointer and key events, PipeWire and WirePlumber for its screen-cast
# stream (positions for the pointer, and screenshots through GStreamer's
# pipewiresrc and videoconvert), the accessibility bus, Python with GObject
# introspection to read it, and ss for the check that the app is connected
# to the test's own compositor only.
RUN dnf install -y --setopt=install_weak_deps=False \
        dbus-daemon mutter pipewire wireplumber \
        gstreamer1 gstreamer1-plugins-base pipewire-gstreamer \
        at-spi2-core python3 python3-gobject-base iproute \
    && dnf clean all

# Non-root user with the host user's UID (podman --userns=keep-id maps host UID
# 1000 to container UID 1000), so files in the workspace keep the right owner.
ARG USERNAME=vscode
ARG USER_UID=1000
RUN useradd --uid ${USER_UID} --create-home --shell /bin/bash ${USERNAME} \
    && echo "${USERNAME} ALL=(ALL) NOPASSWD:ALL" > /etc/sudoers.d/${USERNAME} \
    && mkdir -p /tmp/runtime-${USERNAME} \
    && chown ${USERNAME}: /tmp/runtime-${USERNAME} \
    && chmod 700 /tmp/runtime-${USERNAME}

USER ${USERNAME}
ENV PATH=/home/${USERNAME}/.cargo/bin:${PATH}

# Install the toolchain pinned in rust-toolchain.toml into the image, so a
# fresh container does not download it again.
COPY --chown=${USERNAME} rust-toolchain.toml /tmp/toolchain/rust-toolchain.toml
RUN rustup-init -y --no-modify-path --profile minimal --default-toolchain none \
    && cd /tmp/toolchain && rustup toolchain install \
    && rustup default "$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)" \
    && rustc --version \
    && mkdir -p /home/${USERNAME}/.cargo/registry
