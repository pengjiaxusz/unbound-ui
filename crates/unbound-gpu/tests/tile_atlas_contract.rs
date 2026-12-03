//! Bindless 512 外部槽位、固定格 RGBA8 瓦片图集池与 GPU 显存预算回退契约回归测试（#642 / #643）。
//!
//! 覆盖以下纯 CPU 可确定性验证的公开契约：
//! 1. 512 外部 Bindless 槽位分配、满槽边界、越界/重复释放防下溢与最低槽位复用；
//! 2. `Standard2080`（4×4=16 格）与 `Large4160`（8×8=64 格）布局几何、自定义边界校验与字节长度校验；
//! 3. `TileAtlasAllocator` 固定格分配、0 预算钳制、满页 LRU 原地覆写、冷页按帧回收与复用重置；
//! 4. Halo 内缩 UV 精度（相邻格严格留出 `2 * halo_px / page_px` 隔离带防渗色）及边缘局部瓦片 UV；
//! 5. `build_gpu_vram_telemetry` 在具备与缺失 `VK_EXT_memory_budget` 扩展时的精确累加与安全回退。

use ash::vk;
use unbound_gpu::device::{build_gpu_vram_telemetry, sum_device_local_heap_bytes};
use unbound_gpu::inspector::{ExtendedExternalSlots, EXTENDED_EXTERNAL_SLOTS};
use unbound_gpu::pipeline::{
    ExternalTextureSlots, EXTERNAL_TEXTURE_BASE, EXTERNAL_TEXTURE_SLOTS, MAX_RGBA_BINDLESS_SLOTS,
};
use unbound_gpu::tile_atlas::{
    compute_tile_cell_uv, validate_tile_rgba8_bytes, TileAtlasAllocator, TileAtlasLayout,
    TileAtlasPagePreset, DEFAULT_CELL_PX, DEFAULT_TILE_HALO_PX, DEFAULT_TILE_PX, MAX_TILE_GRID_DIM,
    MAX_TILE_PAGE_DIM, RGBA8_BYTES_PER_PIXEL,
};

#[test]
fn external_bindless_slots_512_full_exhaustion_double_free_and_lowest_reuse() {
    assert_eq!(EXTERNAL_TEXTURE_BASE, 48);
    assert_eq!(EXTENDED_EXTERNAL_SLOTS, 512);
    assert_eq!(EXTERNAL_TEXTURE_SLOTS, 512);
    assert_eq!(MAX_RGBA_BINDLESS_SLOTS, 560);

    let mut slots = ExternalTextureSlots::new();
    assert_eq!(slots.used(), 0);
    assert!(!ExternalTextureSlots::owns(0));
    assert!(!ExternalTextureSlots::owns(EXTERNAL_TEXTURE_BASE - 1));
    assert!(ExternalTextureSlots::owns(EXTERNAL_TEXTURE_BASE));
    assert!(ExternalTextureSlots::owns(MAX_RGBA_BINDLESS_SLOTS - 1));
    assert!(!ExternalTextureSlots::owns(MAX_RGBA_BINDLESS_SLOTS));

    // 连续分配全部 512 个槽位，验证严格覆盖 48..560。
    let mut allocated = Vec::with_capacity(512);
    for expected in EXTERNAL_TEXTURE_BASE..MAX_RGBA_BINDLESS_SLOTS {
        let slot = slots.allocate().expect("slot must allocate before full");
        assert_eq!(slot, expected);
        assert!(ExternalTextureSlots::owns(slot));
        allocated.push(slot);
    }
    assert_eq!(allocated.len(), 512);
    assert_eq!(slots.used(), 512);

    // 满槽边界：第 513 次分配必须返回 None，且水位不变。
    assert_eq!(slots.allocate(), None);
    assert_eq!(slots.used(), 512);

    // 越界释放必须返回 false 且不破坏已分配状态。
    assert!(!slots.release(0));
    assert!(!slots.release(EXTERNAL_TEXTURE_BASE - 1));
    assert!(!slots.release(MAX_RGBA_BINDLESS_SLOTS));
    assert!(!slots.release(u32::MAX));
    assert_eq!(slots.used(), 512);

    // 乱序释放 3 个槽位（含首槽、中槽与尾槽），重复释放必须幂等返回 false。
    let s_tail = MAX_RGBA_BINDLESS_SLOTS - 1;
    let s_mid = EXTERNAL_TEXTURE_BASE + 257;
    let s_head = EXTERNAL_TEXTURE_BASE;
    assert!(slots.release(s_tail));
    assert!(!slots.release(s_tail));
    assert!(slots.release(s_mid));
    assert!(!slots.release(s_mid));
    assert!(slots.release(s_head));
    assert!(!slots.release(s_head));
    assert_eq!(slots.used(), 509);

    // 再次分配必须优先复用索引最小的空闲槽位。
    assert_eq!(slots.allocate(), Some(s_head));
    assert_eq!(slots.allocate(), Some(s_mid));
    assert_eq!(slots.allocate(), Some(s_tail));
    assert_eq!(slots.allocate(), None);
    assert_eq!(slots.used(), 512);

    // ExtendedExternalSlots::clear 应完整复位所有 8×u64 位图字。
    let mut raw = ExtendedExternalSlots::new(EXTERNAL_TEXTURE_BASE);
    for _ in 0..512 {
        assert!(raw.allocate().is_some());
    }
    assert_eq!(raw.used(), 512);
    raw.clear();
    assert_eq!(raw.used(), 0);
    assert_eq!(raw.allocate(), Some(EXTERNAL_TEXTURE_BASE));
}

#[test]
fn tile_atlas_presets_2080_4160_and_custom_validation() {
    assert_eq!(DEFAULT_TILE_PX, 512);
    assert_eq!(DEFAULT_TILE_HALO_PX, 4);
    assert_eq!(DEFAULT_CELL_PX, 520);

    let std_layout = TileAtlasLayout::from_preset(TileAtlasPagePreset::Standard2080);
    assert_eq!(std_layout.grid_dim, 4);
    assert_eq!(std_layout.cells_per_page(), 16);
    assert_eq!(std_layout.cell_px(), 520);
    assert_eq!(std_layout.page_px(), 2080);
    assert_eq!(
        std_layout.cell_byte_len(),
        520 * 520 * RGBA8_BYTES_PER_PIXEL
    );
    assert_eq!(std_layout.page_vram_bytes(), 2080 * 2080 * 4);

    let large_layout = TileAtlasLayout::from_preset(TileAtlasPagePreset::Large4160);
    assert_eq!(large_layout.grid_dim, 8);
    assert_eq!(large_layout.cells_per_page(), 64);
    assert_eq!(large_layout.cell_px(), 520);
    assert_eq!(large_layout.page_px(), 4160);
    assert_eq!(large_layout.page_vram_bytes(), 4160 * 4160 * 4);

    // 边界非法参数必须拒绝。
    assert!(TileAtlasLayout::custom(0, 4, 4).is_err());
    assert!(TileAtlasLayout::custom(512, 4, 0).is_err());
    assert!(TileAtlasLayout::custom(512, 4, MAX_TILE_GRID_DIM + 1).is_err());
    assert!(TileAtlasLayout::custom(MAX_TILE_PAGE_DIM, 1, 1).is_err());
    assert!(TileAtlasLayout::custom(512, u32::MAX, 2).is_err());

    // RGBA8 单格字节长度精确校验。
    let exact = vec![0u8; std_layout.cell_byte_len()];
    assert!(validate_tile_rgba8_bytes(std_layout, &exact).is_ok());
    assert!(validate_tile_rgba8_bytes(std_layout, &exact[..exact.len() - 1]).is_err());
    assert!(validate_tile_rgba8_bytes(std_layout, &[]).is_err());
}

#[test]
fn tile_atlas_allocator_2080_and_4160_growth_and_lru_in_place_eviction() {
    // 1. Standard2080：满 16 格后扩容第 2 页，0 预算参数会被钳制为至少 1 页。
    let std_layout = TileAtlasLayout::from_preset(TileAtlasPagePreset::Standard2080);
    let clamped_alloc: TileAtlasAllocator<u64> = TileAtlasAllocator::new(std_layout, 0, 10);
    assert_eq!(clamped_alloc.max_pages(), 1);

    let mut alloc: TileAtlasAllocator<u64> = TileAtlasAllocator::new(std_layout, 2, 10);
    for key in 0..16u64 {
        let out = alloc
            .allocate_or_evict(key)
            .expect("page 0 cell must allocate");
        assert_eq!(out.location.page_id, 0);
        assert_eq!(out.location.cell_index, key as u32);
        assert_eq!(out.created_page, key == 0);
        assert_eq!(out.evicted, None);
    }
    assert_eq!(alloc.page_count(), 1);
    assert_eq!(alloc.resident_count(), 16);

    // 第 17 个瓦片触发创建第 2 页。
    let out16 = alloc.allocate_or_evict(16).expect("page 1 must be created");
    assert!(out16.created_page);
    assert_eq!(out16.location.page_id, 1);
    assert_eq!(out16.location.cell_index, 0);
    assert_eq!(alloc.page_count(), 2);

    // 填满第 2 页（共 32 格）。
    for key in 17..32u64 {
        let out = alloc
            .allocate_or_evict(key)
            .expect("page 1 cell must allocate");
        assert!(!out.created_page);
        assert_eq!(out.location.page_id, 1);
        assert_eq!(out.evicted, None);
    }
    assert_eq!(alloc.resident_count(), 32);
    assert_eq!(alloc.vram_bytes(), std_layout.page_vram_bytes() * 2);

    // 推进帧并 touch key 0，使 key 1 成为最久未使用淘汰目标。
    let _ = alloc.advance_frame();
    let loc0 = alloc.touch(&0).expect("key 0 must be resident");
    assert_eq!(loc0.page_id, 0);
    assert_eq!(loc0.cell_index, 0);
    let expected_victim_loc = alloc.locate(&1).expect("key 1 must be resident");

    // 再次分配已驻留键 0：不创建新页、不淘汰、原地复用。
    let rehit = alloc
        .allocate_or_evict(0)
        .expect("existing key must reuse cell");
    assert_eq!(rehit.location, loc0);
    assert!(!rehit.created_page);
    assert_eq!(rehit.evicted, None);

    // 满页上限触发 LRU 原地覆写：淘汰 key 1 并直接接管其物理格，页数严格保持 2。
    let evicted = alloc
        .allocate_or_evict(999)
        .expect("full pool must evict LRU victim in place");
    assert!(!evicted.created_page);
    assert_eq!(evicted.evicted, Some(1));
    assert_eq!(evicted.location, expected_victim_loc);
    assert_eq!(alloc.page_count(), 2);
    assert_eq!(alloc.resident_count(), 32);
    assert_eq!(alloc.locate(&1), None);
    assert_eq!(alloc.locate(&999), Some(expected_victim_loc));

    // 2. Large4160：单页容纳 64 格，第 65 格直接 LRU 原地淘汰第 0 格。
    let large_layout = TileAtlasLayout::from_preset(TileAtlasPagePreset::Large4160);
    let mut large_alloc: TileAtlasAllocator<u64> = TileAtlasAllocator::new(large_layout, 1, 5);
    for key in 0..64u64 {
        let out = large_alloc
            .allocate_or_evict(key)
            .expect("4160 page cell must allocate");
        assert_eq!(out.location.page_id, 0);
        assert_eq!(out.location.cell_index, key as u32);
        assert_eq!(out.evicted, None);
    }
    assert_eq!(large_alloc.resident_count(), 64);
    assert_eq!(large_alloc.vram_bytes(), large_layout.page_vram_bytes());

    let large_evict = large_alloc
        .allocate_or_evict(64)
        .expect("65th tile must evict key 0 in place");
    assert!(!large_evict.created_page);
    assert_eq!(large_evict.evicted, Some(0));
    assert_eq!(large_evict.location.page_id, 0);
    assert_eq!(large_evict.location.cell_index, 0);
    assert_eq!(large_alloc.page_count(), 1);
}

#[test]
fn tile_atlas_cold_page_reclamation_and_double_release_safety() {
    let layout = TileAtlasLayout::from_preset(TileAtlasPagePreset::Standard2080);
    let retain_frames = 3u64;
    let mut alloc: TileAtlasAllocator<u64> = TileAtlasAllocator::new(layout, 4, retain_frames);

    // 分配 1 个瓦片后释放，测试重复释放幂等性。
    let out = alloc.allocate_or_evict(10).expect("allocate tile 10");
    let page_id = out.location.page_id;
    assert_eq!(alloc.page_occupied_count(page_id), Some(1));

    assert_eq!(alloc.release(&10), Some(out.location));
    assert_eq!(alloc.release(&10), None);
    assert_eq!(alloc.release(&9999), None);
    assert_eq!(alloc.page_occupied_count(page_id), Some(0));
    assert_eq!(alloc.resident_count(), 0);

    // 未满 retain_frames 帧时冷页保持存活。
    for _ in 0..(retain_frames - 1) {
        let _ = alloc.advance_frame();
        assert!(alloc.reclaim_cold_pages().is_empty());
        assert_eq!(alloc.page_count(), 1);
    }

    // 在回收前重新复用该空页，必须清除空置计时，不再被回收。
    let reused = alloc.allocate_or_evict(20).expect("reuse warm empty page");
    assert!(!reused.created_page);
    assert_eq!(reused.location.page_id, page_id);
    let _ = alloc.advance_frame();
    assert!(alloc.reclaim_cold_pages().is_empty());

    // 再次清空并完整等待 retain_frames 帧：精确触发冷页回收。
    assert!(alloc.release(&20).is_some());
    for step in 1..=retain_frames {
        let _ = alloc.advance_frame();
        let reclaimed = alloc.reclaim_cold_pages();
        if step < retain_frames {
            assert!(reclaimed.is_empty());
            assert_eq!(alloc.page_count(), 1);
        } else {
            assert_eq!(reclaimed, vec![page_id]);
            assert_eq!(alloc.page_count(), 0);
            assert_eq!(alloc.vram_bytes(), 0);
        }
    }

    // 阈值为 0 时，空页在当帧即刻可回收。
    alloc.set_cold_page_retain_frames(0);
    let p_zero = alloc.allocate_or_evict(30).expect("alloc").location.page_id;
    assert!(alloc.release(&30).is_some());
    assert_eq!(alloc.reclaim_cold_pages(), vec![p_zero]);
    assert_eq!(alloc.page_count(), 0);
}

#[test]
fn tile_atlas_halo_uv_inset_precision_prevents_neighbor_bleed() {
    for preset in [
        TileAtlasPagePreset::Standard2080,
        TileAtlasPagePreset::Large4160,
    ] {
        let layout = TileAtlasLayout::from_preset(preset);
        let page_f = layout.page_px() as f32;
        let expected_span = layout.tile_px as f32 / page_f;
        let expected_gap = (layout.halo_px * 2) as f32 / page_f;

        for cell in 0..layout.cells_per_page() {
            let uv = compute_tile_cell_uv(layout, cell).expect("in-range cell UV must exist");
            assert_eq!(layout.cell_uv_bounds(cell), Some(uv));
            let [u0, v0, u1, v1] = uv;

            let (ox, oy) = layout.cell_origin(cell).expect("cell origin must exist");
            let exp_u0 = (ox + layout.halo_px) as f32 / page_f;
            let exp_v0 = (oy + layout.halo_px) as f32 / page_f;
            let exp_u1 = (ox + layout.halo_px + layout.tile_px) as f32 / page_f;
            let exp_v1 = (oy + layout.halo_px + layout.tile_px) as f32 / page_f;

            assert!((u0 - exp_u0).abs() < 1e-6);
            assert!((v0 - exp_v0).abs() < 1e-6);
            assert!((u1 - exp_u1).abs() < 1e-6);
            assert!((v1 - exp_v1).abs() < 1e-6);
            assert!(((u1 - u0) - expected_span).abs() < 1e-6);
            assert!(((v1 - v0) - expected_span).abs() < 1e-6);
            assert!(u0 > 0.0 && v0 > 0.0 && u1 < 1.0 && v1 < 1.0);
        }

        // 相邻格之间水平与垂直隔离带严格等于 2 * halo_px / page_px（8px）。
        let uv_00 = layout.cell_uv_bounds(0).expect("cell 0");
        let uv_10 = layout.cell_uv_bounds(1).expect("cell 1");
        let uv_01 = layout
            .cell_uv_bounds(layout.grid_dim)
            .expect("next row cell");
        assert!(((uv_10[0] - uv_00[2]) - expected_gap).abs() < 1e-6);
        assert!(((uv_01[1] - uv_00[3]) - expected_gap).abs() < 1e-6);

        // 越界格索引与超尺寸局部瓦片必须返回 None。
        assert_eq!(layout.cell_uv_bounds(layout.cells_per_page()), None);
        assert_eq!(
            layout.cell_uv_bounds_subrect(0, layout.tile_px + 1, layout.tile_px),
            None
        );
        assert_eq!(
            layout.cell_uv_bounds_subrect(0, layout.tile_px, layout.tile_px + 1),
            None
        );

        // 边缘局部瓦片（256×128）UV 精确缩放且保留起始 Halo 偏移。
        let sub = layout
            .cell_uv_bounds_subrect(0, 256, 128)
            .expect("valid subrect");
        assert!((sub[0] - layout.halo_px as f32 / page_f).abs() < 1e-6);
        assert!((sub[1] - layout.halo_px as f32 / page_f).abs() < 1e-6);
        assert!(((sub[2] - sub[0]) - 256.0 / page_f).abs() < 1e-6);
        assert!(((sub[3] - sub[1]) - 128.0 / page_f).abs() < 1e-6);
    }
}

#[test]
fn gpu_vram_telemetry_sums_device_local_heaps_and_falls_back_without_budget_ext() {
    let mut props = vk::PhysicalDeviceMemoryProperties {
        memory_heap_count: 3,
        ..Default::default()
    };
    // Heap 0: DEVICE_LOCAL 8 GiB
    props.memory_heaps[0] = vk::MemoryHeap {
        size: 8 * 1024 * 1024 * 1024,
        flags: vk::MemoryHeapFlags::DEVICE_LOCAL,
    };
    // Heap 1: Host RAM 32 GiB（非 DEVICE_LOCAL，绝不能混入 VRAM 统计）
    props.memory_heaps[1] = vk::MemoryHeap {
        size: 32 * 1024 * 1024 * 1024,
        flags: vk::MemoryHeapFlags::empty(),
    };
    // Heap 2: DEVICE_LOCAL BAR 256 MiB
    props.memory_heaps[2] = vk::MemoryHeap {
        size: 256 * 1024 * 1024,
        flags: vk::MemoryHeapFlags::DEVICE_LOCAL,
    };

    let expected_total = 8 * 1024 * 1024 * 1024 + 256 * 1024 * 1024;
    assert_eq!(sum_device_local_heap_bytes(&props), expected_total);

    // 路径 A：启用 VK_EXT_memory_budget 扩展，仅汇总 DEVICE_LOCAL 堆的预算与占用。
    let budgets = [
        7 * 1024 * 1024 * 1024,
        24 * 1024 * 1024 * 1024,
        200 * 1024 * 1024,
    ];
    let usages = [512 * 1024 * 1024, 4 * 1024 * 1024 * 1024, 32 * 1024 * 1024];
    let with_ext = build_gpu_vram_telemetry(&props, Some(&budgets), Some(&usages), 999, 16_384);
    assert!(with_ext.supports_memory_budget_ext);
    assert_eq!(with_ext.device_local_total_bytes, expected_total);
    assert_eq!(
        with_ext.budget_bytes,
        7 * 1024 * 1024 * 1024 + 200 * 1024 * 1024
    );
    assert_eq!(with_ext.usage_bytes, 512 * 1024 * 1024 + 32 * 1024 * 1024);
    assert_eq!(with_ext.max_image_dimension_2d, 16_384);

    // 路径 B：无 VK_EXT_memory_budget 扩展，安全回退为 total 与 tracked_vram_bytes。
    let tracked = 128 * 1024 * 1024;
    let fallback = build_gpu_vram_telemetry(&props, None, None, tracked, 8192);
    assert!(!fallback.supports_memory_budget_ext);
    assert_eq!(fallback.device_local_total_bytes, expected_total);
    assert_eq!(fallback.budget_bytes, expected_total);
    assert_eq!(fallback.usage_bytes, tracked);
    assert_eq!(fallback.max_image_dimension_2d, 8192);

    // 路径 C：仅提供半侧数组或 0 堆场景，安全回退且不 panic。
    let partial = build_gpu_vram_telemetry(&props, Some(&budgets), None, tracked, 4096);
    assert!(!partial.supports_memory_budget_ext);
    assert_eq!(partial.budget_bytes, expected_total);
    assert_eq!(partial.usage_bytes, tracked);

    let zero_props = vk::PhysicalDeviceMemoryProperties::default();
    let zero_fallback = build_gpu_vram_telemetry(&zero_props, None, None, 0, 0);
    assert_eq!(zero_fallback.device_local_total_bytes, 0);
    assert_eq!(zero_fallback.budget_bytes, 0);
    assert_eq!(zero_fallback.usage_bytes, 0);
}
