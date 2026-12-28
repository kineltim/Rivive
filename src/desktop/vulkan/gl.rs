//! Context negotiation for native OpenGL and GLES. ANGLE has its own policy.
use super::{Backend, Options, gpu};
use anyhow::{Context, Result, anyhow};

type Version = [i32; 3];
const GL: Version = [3, 3, 0];
const ES: Version = [3, 0, 0];

pub(super) fn version(o: &Options) -> Version {
    [o.gfx_gl_major, o.gfx_gl_minor, o.gfx_gl_patch]
}

pub(super) fn set_version(o: &mut Options, v: Version) {
    [o.gfx_gl_major, o.gfx_gl_minor, o.gfx_gl_patch] = v;
}

pub(super) fn instance(
    label: &str,
    [major, minor, _]: Version,
    descriptor: gpu::InstanceDescriptor,
) -> gpu::Instance {
    #[cfg(any(target_os = "linux", windows))]
    if label == "OpenGL" {
        return gpu::hal::gles::with_desktop_version((major, minor), || {
            gpu::Instance::new(descriptor)
        });
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    let _ = (label, major, minor);
    gpu::Instance::new(descriptor)
}

// DDNet's GL 2.0 (Intel) and 1.5 (array analysis) fallbacks are below
// wgpu's minimum. Retrying the same driver with less MSAA cannot help.
#[derive(Debug)]
pub(super) struct RejectDriver;
impl std::fmt::Display for RejectDriver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("skipping remaining context attempts for this backend")
    }
}

pub(super) fn try_versions<T>(
    backend: Backend,
    options: &mut Options,
    mut open: impl FnMut(&mut Options) -> Result<T>,
) -> Result<T> {
    let original = version(options);
    let [major, minor, _] = original;
    // Neither EGL nor WGL accepts a patch number. Legacy DDNet settings
    // (including the Vulkan default 1.1) map to the lowest usable context.
    let (first, minimum) = match backend.name {
        "OpenGL" if major >= 4 => ([major, minor, 0].min([4, 6, 0]), GL),
        "OpenGL" => (GL, GL),
        "OpenGL ES" => ([major, minor, 0].clamp(ES, [3, 2, 0]), ES),
        _ => return open(options),
    };
    let mut next = if options.gfx_driver_is_blocked != 0 {
        minimum
    } else {
        first
    };
    if next != original {
        eprintln!(
            "Rivive {}: configured {original:?}, using {next:?} (blocked: {})",
            backend.name, options.gfx_driver_is_blocked
        );
    }
    loop {
        set_version(options, next);
        eprintln!(
            "Rivive {}: requesting {}.{} context",
            backend.name, next[0], next[1]
        );
        match open(options) {
            Ok(value) => return Ok(value),
            Err(error) if next == minimum || error.is::<RejectDriver>() => {
                set_version(options, original);
                return Err(error);
            }
            Err(_) => {
                next = match next {
                    [3, 2, 0] => [3, 1, 0],
                    _ => minimum,
                };
                eprintln!(
                    "Rivive {}: retrying with {}.{}",
                    backend.name, next[0], next[1]
                );
            }
        }
    }
}

pub(super) fn check_driver(options: &mut Options, blocked: bool, driver: &str) -> Result<()> {
    if blocked && version(options) == GL {
        options.gfx_driver_is_blocked = 1;
        options.gfx_3d_texture_analysis_ran = 0;
        return Err(anyhow!(
            "blocked OpenGL driver: {driver}; GL 2.0 unavailable in wgpu"
        ))
        .context(RejectDriver);
    }
    if !blocked && options.gfx_driver_is_blocked != 0 {
        options.gfx_driver_is_blocked = 0;
        options.gfx_3d_texture_analysis_ran = 0;
        eprintln!("Rivive: GL driver no longer blocked: {driver}; rechecking texture arrays");
    }
    Ok(())
}

pub(super) fn verify_sampling(
    options: &mut Options,
    cache: &mut [String; 2],
    key: [String; 2],
    analyze: impl FnOnce() -> Result<()>,
) -> Result<()> {
    if options.gfx_3d_texture_analysis_ran == 0 || *cache != key {
        options.gfx_3d_texture_analysis_ran = 0;
        analyze()
            .context("GL array sampling failed")
            .context(RejectDriver)?;
        *cache = key;
        options.gfx_3d_texture_analysis_ran = 1;
        eprintln!("Rivive: texture array analysis passed");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn backend(name: &'static str) -> Backend {
        Backend {
            name,
            api: gpu::Backends::GL,
        }
    }

    #[test]
    fn requests_supported_contexts_and_saves_only_success() {
        for (api, config, expected) in [
            ("OpenGL", [1, 1, 0], vec![GL]),
            ("OpenGL", [3, 5, 0], vec![GL]),
            ("OpenGL", [4, 1, 2], vec![[4, 1, 0], GL]),
            ("OpenGL", [9, 0, 0], vec![[4, 6, 0], GL]),
            ("OpenGL ES", [4, 6, 0], vec![[3, 2, 0], [3, 1, 0], ES]),
            ("OpenGL ES", [3, 1, 0], vec![[3, 1, 0], ES]),
        ] {
            let mut options = Options::default();
            set_version(&mut options, config);
            let mut attempts = vec![];
            let result = try_versions(backend(api), &mut options, |o| {
                attempts.push(version(o));
                anyhow::ensure!(
                    version(o) == *expected.last().unwrap(),
                    "context unavailable"
                );
                Ok(())
            });
            result.unwrap();
            assert_eq!(attempts, expected);
            assert_eq!(version(&options), *expected.last().unwrap());
        }
    }

    #[test]
    fn blocked_driver_rechecked_at_baseline_and_cache_invalidated() {
        let mut options = Options::default();
        let gl = backend("OpenGL");
        for _ in 0..2 {
            let error =
                try_versions(gl, &mut options, |o| check_driver(o, true, "Intel")).unwrap_err();
            assert!(error.is::<RejectDriver>());
            assert_eq!(options.gfx_driver_is_blocked, 1);
        }
        set_version(&mut options, [4, 5, 0]);
        options.gfx_3d_texture_analysis_ran = 1;
        try_versions(gl, &mut options, |o| check_driver(o, false, "updated")).unwrap();
        assert_eq!(version(&options), GL);
        assert_eq!(options.gfx_driver_is_blocked, 0);
        assert_eq!(options.gfx_3d_texture_analysis_ran, 0);
        set_version(&mut options, [4, 5, 0]);
        try_versions(gl, &mut options, |o| check_driver(o, true, "Intel")).unwrap();
        assert_eq!(version(&options), [4, 5, 0]);
    }

    #[test]
    fn failed_analysis_does_not_poison_cache_or_retry_same_driver() {
        let mut options = Options {
            gfx_3d_texture_analysis_ran: 1,
            ..Default::default()
        };
        let original = [4, 5, 1];
        set_version(&mut options, original);
        let mut cache = ["GPU".to_owned(), "old".to_owned()];
        let new = ["GPU".to_owned(), "new".to_owned()];
        let mut attempts = 0;
        let error = try_versions(backend("OpenGL"), &mut options, |o| {
            attempts += 1;
            verify_sampling(o, &mut cache, new.clone(), || Err(anyhow!("bad pixels")))
        })
        .unwrap_err();
        assert!(error.is::<RejectDriver>());
        assert_eq!(attempts, 1);
        assert_eq!(version(&options), original);
        assert_eq!(options.gfx_3d_texture_analysis_ran, 0);
        assert_eq!(cache[1], "old");
        verify_sampling(&mut options, &mut cache, new.clone(), || Ok(())).unwrap();
        assert_eq!(cache, new);
        verify_sampling(&mut options, &mut cache, new, || panic!("cache miss")).unwrap();
    }

    #[test]
    fn angle_and_native_backends_preserve_gl_preferences() {
        for name in ["DirectX 11", "DirectX 12", "Metal", "Vulkan"] {
            let mut options = Options {
                gfx_driver_is_blocked: 1,
                ..Default::default()
            };
            let config = [4, 5, 1];
            set_version(&mut options, config);
            try_versions(backend(name), &mut options, |o| {
                assert_eq!(version(o), config);
                assert_eq!(o.gfx_driver_is_blocked, 1);
                Ok(())
            })
            .unwrap();
        }
    }
}
