// Responsibility: Keeps the per-view bind groups a draw binds, rebuilding one only when the views it names are new.

/// The identities a cached bind group was built for.
///
/// wgpu's ids are unique per instance and never reused, so a rebuilt layer target is a new
/// view id: the entry still pointing at the retired view falls out of the cache rather than
/// being handed to another layer's draw. That is what lets one cache serve every layer of a
/// frame, where a cache keyed on the *shader* would pin one layer's snapshot onto the next.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct BindGroupKey {
    /// The resources themselves, not handles to them: `wgpu` 30 dropped `Id`/`global_id`, and its
    /// handles compare and hash by the resource behind them, so owning a clone in the key is both
    /// the identity and the guarantee that the key cannot outlive what it names.
    layout: wgpu::BindGroupLayout,
    first: wgpu::TextureView,
    /// The target of an effect group. `None` for the one-texture shape a capture binds.
    second: Option<wgpu::TextureView>,
    /// The uniform block the group's dynamic offset indexes, or 0 when it has none.
    uniform_size: u64,
}

impl BindGroupKey {
    /// A capture or accumulated group: one texture and the sampler.
    pub(super) fn single(layout: &wgpu::BindGroupLayout, view: &wgpu::TextureView) -> Self {
        Self {
            layout: layout.clone(),
            first: view.clone(),
            second: None,
            uniform_size: 0,
        }
    }

    /// An effect group: source, target, sampler, and the size of the uniform block behind it.
    pub(super) fn pair(
        layout: &wgpu::BindGroupLayout,
        src: &wgpu::TextureView,
        dst: &wgpu::TextureView,
        uniform_size: usize,
    ) -> Self {
        Self {
            layout: layout.clone(),
            first: src.clone(),
            second: Some(dst.clone()),
            uniform_size: uniform_size as u64,
        }
    }
}

/// What an effect group binds: the pair, and the uniform block its dynamic offset indexes.
pub(crate) struct EffectGroupSpec<'a> {
    pub layout: &'a wgpu::BindGroupLayout,
    pub src: &'a wgpu::TextureView,
    pub dst: &'a wgpu::TextureView,
    /// The ring every group's uniform block lives in, bound whole: the offset is dynamic.
    pub uniform_buf: &'a wgpu::Buffer,
    pub uniform_size: usize,
}

/// What a capture group binds: one texture and the sampler.
pub(crate) struct CaptureGroupSpec<'a> {
    pub layout: &'a wgpu::BindGroupLayout,
    pub view: &'a wgpu::TextureView,
}

/// View pairs kept resident.
///
/// A frame binds one pair per effect draw; the slack holds the groups a slot rebuild allocates
/// before their retired views age out, so the cache never has to be flushed to stay bounded.
const MAX_BIND_GROUPS: usize = 128;

struct Cached {
    group: wgpu::BindGroup,
    last_used: u64,
}

/// Bind groups keyed on the views they name, evicted least-recently-used.
///
/// The groups hold references to the textures they bind, so an entry that outlives its views
/// keeps those textures alive: the cap is what bounds that, not the frame.
#[derive(Default)]
pub(super) struct BindGroupCache {
    groups: rustc_hash::FxHashMap<BindGroupKey, Cached>,
    clock: u64,
}

impl BindGroupCache {
    /// Hands the group for `key` to `use_group`, building it with `create` only when no live
    /// entry names the same views. Answers whether this call built it.
    ///
    /// The group is lent rather than returned because `wgpu::BindGroup` is not `Clone`: what a
    /// draw does with it is bind it, and that is over before the cache is needed again.
    pub(super) fn with_group(
        &mut self,
        key: BindGroupKey,
        create: impl FnOnce() -> wgpu::BindGroup,
        use_group: impl FnOnce(&wgpu::BindGroup),
    ) -> bool {
        self.clock += 1;
        if let Some(cached) = self.groups.get_mut(&key) {
            cached.last_used = self.clock;
            use_group(&cached.group);
            return false;
        }
        let group = create();
        if self.groups.len() >= MAX_BIND_GROUPS {
            self.evict_oldest();
        }
        self.groups.insert(
            key.clone(),
            Cached {
                last_used: self.clock,
                group,
            },
        );
        use_group(&self.groups[&key].group);
        true
    }

    fn evict_oldest(&mut self) {
        let Some(oldest) = self
            .groups
            .iter()
            .min_by_key(|(_, cached)| cached.last_used)
            .map(|(key, _)| key.clone())
        else {
            return;
        };
        self.groups.remove(&oldest);
    }

    pub(super) fn clear(&mut self) {
        self.groups.clear();
    }
}

impl super::MaterialPipelineCache {
    /// Runs `use_group` on the group an effect draw reads its source and writes its target
    /// through. Answers whether the group had to be built.
    ///
    /// The uniforms are a dynamic offset into a ring, so the group depends on the view pair
    /// and the block's size, never on the paint: one group serves every draw that binds the
    /// same pair, in this frame and the next, for as long as those views live.
    pub(crate) fn with_effect_bind_group(
        &self,
        device: &wgpu::Device,
        sampler: &wgpu::Sampler,
        spec: EffectGroupSpec<'_>,
        use_group: impl FnOnce(&wgpu::BindGroup),
    ) -> bool {
        let EffectGroupSpec {
            layout,
            src,
            dst,
            uniform_buf,
            uniform_size,
        } = spec;
        let key = BindGroupKey::pair(layout, src, dst, uniform_size);
        self.bind_groups
            .borrow_mut()
            .with_group(
                key,
                || {
                    let mut entries = vec![
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(src),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(dst),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Sampler(sampler),
                        },
                    ];
                    if uniform_size > 0 {
                        entries.push(wgpu::BindGroupEntry {
                            binding: 3,
                            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer: uniform_buf,
                                offset: 0,
                                size: wgpu::BufferSize::new(
                                    uniform_size.max(16).next_multiple_of(16) as u64
                                ),
                            }),
                        });
                    }
                    device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("riode-effect-g1-bg"),
                        layout,
                        entries: &entries,
                    })
                },
                use_group,
            )
    }

    /// Runs `use_group` on the group a group samples its capture or the previous group's
    /// output through. Answers whether the group had to be built.
    pub(crate) fn with_capture_bind_group(
        &self,
        device: &wgpu::Device,
        sampler: &wgpu::Sampler,
        spec: CaptureGroupSpec<'_>,
        use_group: impl FnOnce(&wgpu::BindGroup),
    ) -> bool {
        let CaptureGroupSpec { layout, view } = spec;
        let key = BindGroupKey::single(layout, view);
        self.bind_groups
            .borrow_mut()
            .with_group(
                key,
                || {
                    device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("riode-material-capture-bg"),
                        layout,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: wgpu::BindingResource::TextureView(view),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::Sampler(sampler),
                            },
                        ],
                    })
                },
                use_group,
            )
    }
}
