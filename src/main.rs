mod config;
mod domain;
mod downloader;
mod library;
mod player;
mod runtime;
mod search;
mod thumbnails;
mod ui;

use eframe::egui;
use std::sync::Arc;

fn print_help() {
    println!(
        "YouTube Local {}\n\
         \n\
         Aplicativo desktop standalone para baixar, organizar e assistir vídeos do YouTube offline.\n\
         \n\
         USO:\n    youtube-local [OPÇÕES]\n\
         \n\
         OPÇÕES:\n    -h, --help       Mostra esta ajuda\n    -V, --version    Mostra a versão\n\
         \n\
         VARIÁVEIS DE AMBIENTE:\n\
         \x20   YOUTUBE_LOCAL_DATA_DIR      Pasta de dados (configuração e biblioteca padrão)\n\
         \x20   YOUTUBE_LOCAL_RUNTIME_DIR   Pasta com os binários auxiliares (yt-dlp, ffmpeg, deno, libmpv)\n\
         \x20   YOUTUBE_LOCAL_YTDLP         Caminho explícito do yt-dlp\n\
         \x20   YOUTUBE_LOCAL_FFMPEG         Caminho explícito do ffmpeg\n\
         \x20   YOUTUBE_LOCAL_DENO           Caminho explícito do deno\n\
         \x20   YOUTUBE_LOCAL_LIBMPV         Caminho explícito da biblioteca libmpv\n",
        env!("CARGO_PKG_VERSION")
    );
}

/// Builds a 64x64 window icon (red rounded square + white play triangle).
fn app_icon() -> egui::IconData {
    let size = 64u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let radius = 15.0_f32;
    let cx = 32.0_f32;
    let cy = 32.0_f32;
    let half = 29.0_f32;
    let inset = 0.5_f32;
    let (x0, y0, x1, y1) = (-half, -half, half, half);
    let tri = [(-8.0_f32, -13.0_f32), (-8.0, 13.0), (14.0, 0.0)];
    let sign = |p: (f32, f32), a: (f32, f32), b: (f32, f32)| -> f32 {
        (p.0 - b.0) * (a.1 - b.1) - (a.0 - b.0) * (p.1 - b.1)
    };
    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5 - cx;
            let py = y as f32 + 0.5 - cy;
            // Signed distance to a rounded rectangle centered at origin.
            let qx = (px.abs() - (half - radius)).max(0.0);
            let qy = (py.abs() - (half - radius)).max(0.0);
            let inside = qx * qx + qy * qy <= radius * radius
                && px >= x0 - inset
                && px <= x1 + inset
                && py >= y0 - inset
                && py <= y1 + inset;
            if !inside {
                continue;
            }
            let p = (px, py);
            let d1 = sign(p, tri[0], tri[1]);
            let d2 = sign(p, tri[1], tri[2]);
            let d3 = sign(p, tri[2], tri[0]);
            let in_triangle =
                (d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0) || (d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0);
            let (r, g, b) = if in_triangle {
                (255u8, 255u8, 255u8)
            } else {
                (255u8, 0u8, 0u8)
            };
            let idx = ((y * size + x) * 4) as usize;
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = 255;
        }
    }
    egui::IconData {
        rgba,
        width: size,
        height: size,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print_help();
        return;
    }
    if args.iter().any(|arg| arg == "--version" || arg == "-V") {
        println!("youtube-local {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if let Some(unknown) = args.iter().find(|arg| !arg.is_empty()) {
        eprintln!("youtube-local: opção desconhecida: {unknown}\nUse --help para ver as opções.");
        std::process::exit(2);
    }

    let runtime = runtime::Runtime::discover();
    let env = match ui::AppEnv::load(runtime) {
        Ok(env) => env,
        Err(err) => {
            eprintln!("youtube-local: {err}");
            std::process::exit(1);
        }
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("YouTube Local")
            .with_app_id("youtube-local")
            .with_inner_size([1240.0, 820.0])
            .with_min_inner_size([860.0, 560.0])
            .with_icon(Arc::new(app_icon())),
        ..Default::default()
    };
    let result = eframe::run_native(
        "YouTube Local",
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, env)))),
    );
    if let Err(err) = result {
        eprintln!("youtube-local: falha ao abrir a janela: {err}");
        std::process::exit(1);
    }
}
