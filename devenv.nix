# devenv.nix
{ pkgs, inputs, ... }:

let
  tracy = pkgs.callPackage ./tracy.nix { };

  # `dev` launcher on PATH: delegates to the nushell toolbox. Root resolves
  # via DEVENV_ROOT inside the shell, else the enclosing git checkout, so the
  # command works from any subdirectory.
  devLauncher = pkgs.writeShellScriptBin "dev" ''
    root="''${DEVENV_ROOT:-$(git rev-parse --show-toplevel 2>/dev/null)}"
    if [ -z "$root" ] || [ ! -f "$root/scripts/toolbox.nu" ]; then
      echo "dev: not in the spleen checkout (no DEVENV_ROOT, no git root)" >&2
      exit 2
    fi
    exec ${pkgs.nushell}/bin/nu "$root/scripts/toolbox.nu" "$@"
  '';
in {
  packages = [
    devLauncher
    #blazePkg
    pkgs.bacon
    # Flatpak packaging: `flatpak-builder` builds the manifest, `flatpak` supplies the runtimes,
    # the portal and `appstreamcli`, so a bundle is buildable and lintable inside the devshell
    # rather than on a machine nobody can reproduce.
    pkgs.flatpak-builder
    pkgs.flatpak
    pkgs.appstream
    pkgs.ostree
    pkgs.bubblewrap
    pkgs.bun
    pkgs.nodejs_22
    pkgs.wtype
    pkgs.gh
    pkgs.pkg-config
    pkgs.fontconfig
    pkgs.wayland
    pkgs.pnpm
    pkgs.libxkbcommon
    pkgs.libGL
    pkgs.vulkan-loader
    # hyprland-plugin-riode Hyprland plugin (C++): compiler, build tool, compositor
    # headers + everything hyprland.pc Requires so pkg-config resolves.
    pkgs.gcc
    pkgs.gnumake
    pkgs.hyprland
    pkgs.aquamarine
    pkgs.hyprcursor
    pkgs.hyprgraphics
    pkgs.hyprlang
    pkgs.hyprutils
    pkgs.pixman
    pkgs.libdrm
    pkgs.cairo
    # `<video>`: the decoder is the *platform's* under Flatpak
    # (`org.freedesktop.Platform` ships the GStreamer runtime and its codecs), so the
    # devshell has to carry the same libraries the sandbox will. `gstreamer` is the
    # core (with `gst-launch-1.0`), `gst-plugins-base` provides `gstreamer-app`,
    # `-audio` and `-video` (what the Rust crates link), `-good` carries vp8/vp9/webp
    # and `gst-libav` the mp4/h264 half that a chat app's clip needs.
    pkgs.gst_all_1.gstreamer
    pkgs.gst_all_1.gst-plugins-base
    pkgs.gst_all_1.gst-plugins-good
    pkgs.gst_all_1.gst-libav
    pkgs.glib
    pkgs.libinput
    pkgs.glslang
    # The tool that says which GPU a run used, and a profiler for the CPU half.
    #
    # `vulkaninfo` names the adapters: this machine has an Intel iGPU and an NVIDIA dGPU, and a
    # measurement is only comparable with another one from the same adapter.
    #
    # `perf` is not what the benchmark records: the suite opens the counters itself
    # (`perf_event_open`, in-process), because a child attaching to its parent is refused by
    # `yama/ptrace_scope` however the sysctl is set. The binary is here for a human profiling a
    # session by hand — `perf record -g -- <workload>` — which is a different question. Recording
    # counters in a run still needs `kernel.perf_event_paranoid<=2`; this host defaults to 3, and a
    # run whose counters are denied records that sentence instead of recording zero.
    pkgs.linuxPackages.perf
    pkgs.vulkan-tools
    pkgs.xorg.libxcb
    pkgs.xorg.xcbutil
    pkgs.xorg.xcbutilerrors
    pkgs.xorg.xcbutilwm
    tracy
  ];

  env.LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath [
    pkgs.gst_all_1.gstreamer
    pkgs.gst_all_1.gst-plugins-base
    pkgs.gst_all_1.gst-plugins-good
    pkgs.gst_all_1.gst-libav
    pkgs.glib
    pkgs.wayland
    pkgs.libxkbcommon
    pkgs.libGL
    pkgs.vulkan-loader
    pkgs.xorg.libX11
    pkgs.xorg.libXcursor
    pkgs.xorg.libXrandr
    pkgs.xorg.libXi
  ];

  # One cargo home for every shell, devenv or plain: the registry source path
  # is part of each compilation unit's identity, so a devenv shell using
  # devenv's CARGO_HOME while a plain shell uses ~/.cargo forces a full rebuild
  # of the whole graph every time the two alternate. Pin both to cargo's
  # default so the developer's plain `cargo run` and any devenv invocation
  # share one set of unit dirs.
  env.CARGO_HOME = "${builtins.getEnv "HOME"}/.cargo";

  languages.rust = {
    enable = true;
    channel = "nightly";
    components = [ "rustc" "cargo" "rust-src" "rustfmt" "rust-analyzer" "clippy" ];
    targets = [ "wasm32-unknown-unknown" "x86_64-unknown-linux-gnu" ];
  };

  # Mesa provides portable Vulkan fallback adapters; enterShell appends the
  # host NVIDIA ICD on NixOS when that driver is installed.
  env.VK_DRIVER_FILES = "${pkgs.mesa}/share/vulkan/icd.d/radeon_icd.x86_64.json:${pkgs.mesa}/share/vulkan/icd.d/lvp_icd.x86_64.json";

  enterShell = ''
    [ -f .localrc ] && source .localrc

    # Keep Mesa software fallbacks, but expose the host NVIDIA ICD when present.
    nvidia_icd=/run/opengl-driver/share/vulkan/icd.d/nvidia_icd.json
    if [ -r "$nvidia_icd" ]; then
      case ":$VK_DRIVER_FILES:" in
        *":$nvidia_icd:"*) ;;
        *)
          if [ -n "$VK_DRIVER_FILES" ]; then
            export VK_DRIVER_FILES="$VK_DRIVER_FILES:$nvidia_icd"
          else
            export VK_DRIVER_FILES="$nvidia_icd"
          fi
          ;;
      esac
    fi

    # Auto-register `dev` with Carapace
    spec_dir="''${XDG_CONFIG_HOME:-$HOME/.config}/carapace/specs"
    mkdir -p "$spec_dir"
    ln -sf "''${DEVENV_ROOT:-$PWD}/scripts/dev.yaml" "$spec_dir/dev.yaml"

    dev
  '';

  dotenv.enable = true;
}
