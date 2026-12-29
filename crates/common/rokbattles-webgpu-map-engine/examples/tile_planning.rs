//! Run with `cargo run --release -p rokbattles-webgpu-map-engine --example tile_planning`.
use std::{hint::black_box, time::Instant};

use rokbattles_webgpu_map_engine::{Config, Scene};

fn main() -> Result<(), String> {
    let mut scene = Scene::empty(Config {
        name: "Synthetic map".into(),
        bounds: [0.0, 0.0, 720.0, 720.0],
        image_size: 8192,
        tile_size: 512,
        overlap: 1,
        tile_base_url: "/tiles".into(),
    })?;
    scene.resize(1920.0, 1080.0, 2.0);
    for operation in ["level", "needed_tiles"] {
        for zoom in [1.0, 2.0, 8.0] {
            scene.fit();
            scene.zoom(zoom, 960.0, 540.0);
            let mut total = 0;
            let start = Instant::now();
            for step in 0..100_000 {
                let delta = if step % 200 < 100 { 4.0 } else { -4.0 };
                scene.pan(delta, delta);
                total += if operation == "needed_tiles" {
                    black_box(scene.needed_tiles()).len()
                } else {
                    black_box(scene.level()) as usize
                };
            }
            let elapsed = start.elapsed();
            println!("{operation} {zoom}x: checksum={total} in {elapsed:?}");
        }
    }
    Ok(())
}
