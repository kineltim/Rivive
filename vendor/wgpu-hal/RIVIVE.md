# Rivive graphics backend changes

Source: `wgpu-hal` 30.0.1 from crates.io, archive SHA-256
`b6b7fb58561a792bc237628ba0792e332de418fefe145f13b5ed8201e6d52f58`.
The original licenses are included. Cargo uses this copy via `[patch.crates-io]`.

**Vulkan.** `src/vulkan/adapter.rs` marks repeated `PRESENT` uses as ordered.
In wgpu-core 30.0.1, submitting the rendered surface already transitions
the image to `PRESENT_SRC_KHR` and signals a presentation semaphore. Checking
the same state at presentation used to submit another command buffer. The
transition from a color attachment or copy destination is still required.
When updating, trace a windowed frame and check for one transition to
`PRESENT_SRC_KHR`, no repeated transition, and a semaphore wait at present.

**Linux.** `src/gles/adapter.rs` advertises Immediate for EGL configurations
that support a zero swap interval. `src/gles/egl.rs` applies the configured
interval on first presentation, while the actual window surface is current.
An explicit GLES minor version selects the ES API even when desktop GL is
available. Automatic retains upstream context selection.

**Windows.** `src/gles/wgl.rs` routes an explicit GLES 3.0 request to
`src/gles/angle.rs`. The default path still uses desktop WGL. ANGLE loads
from `angle/` beside the executable and explicitly selects Direct3D 11.
`RIVIVE_DX11_WARP=1` requests Microsoft's software adapter for CI.

**Updating.** Compare the patched files with the pinned crate before upgrading.
Remove individual changes as upstream incorporates them. Check both intervals on
X11 and Wayland and the driver version string for each GL API.
