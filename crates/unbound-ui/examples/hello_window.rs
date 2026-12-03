//! 最小可编译桌面应用示例：演示自绘无边框标题栏、清晰文本渲染与点击主题切换。

use unbound_ui::{
    run_app, AppConfig, AppContext, Rect, ThemeKind, Token, UiCanvas, UnboundApp, Vec2,
};

struct HelloApp {
    clicks: u32,
}

impl UnboundApp for HelloApp {
    fn title(&self) -> &str {
        "Hello Unbound UI"
    }

    fn subtitle(&self) -> &str {
        "Minimal Example"
    }

    fn draw(&mut self, ctx: &AppContext, canvas: &mut UiCanvas<'_>) {
        let content = ctx.content_rect();
        canvas.rect(content, 0.0, Token::SURFACE);

        let card = Rect::new(24.0, content.origin.y + 24.0, 380.0, 120.0);
        canvas.outlined(card, 8.0, Token::SURFACE_RAISED, Token::OUTLINE, 1.0);
        canvas.text(
            Vec2::new(card.origin.x + 16.0, card.origin.y + 20.0),
            "Unbound UI Ready",
            18.0,
            Token::TEXT_PRIMARY,
        );
        canvas.text(
            Vec2::new(card.origin.x + 16.0, card.origin.y + 54.0),
            &format!("Clicks: {} (click card to toggle theme)", self.clicks),
            14.0,
            Token::TEXT_SECONDARY,
        );
    }

    fn on_click(&mut self, ctx: &mut AppContext, x: f32, y: f32) {
        let content = ctx.content_rect();
        if (24.0..=404.0).contains(&x)
            && (content.origin.y + 24.0..=content.origin.y + 144.0).contains(&y)
        {
            self.clicks += 1;
            ctx.toggle_theme();
        }
    }
}

fn main() {
    let config = AppConfig {
        title: String::from("Hello Unbound UI"),
        initial_theme: ThemeKind::Dark,
        ..AppConfig::default()
    };
    if let Err(err) = run_app(config, HelloApp { clicks: 0 }) {
        eprintln!("error: {err}");
    }
}
