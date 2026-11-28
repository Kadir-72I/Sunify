use crate::colors::AmbientPalette;
use crate::theme::BG_BASE;
use iced::widget::canvas::{self, Canvas, Geometry, Gradient, Path};
use iced::{mouse, Color, Element, Length, Point, Rectangle, Renderer, Theme};

pub struct AmbientBg {
    pub palette: AmbientPalette,
    pub energy: f32,
}

#[derive(Default)]
pub struct AmbientBgState {
    cache: canvas::Cache,
    last_palette: Option<AmbientPalette>,
    last_energy: f32,
}

fn draw_radial_bloom(
    frame: &mut canvas::Frame,
    center: Point,
    radius: f32,
    color: Color,
    peak_alpha: f32,
) {
    let steps = 6usize;
    for i in (0..steps).rev() {
        let t = (i + 1) as f32 / steps as f32;
        let r = radius * t;
        let a = peak_alpha * (1.0 - t * 0.84).powf(2.0) * 0.18;
        if a > 0.001 {
            frame.fill(&Path::circle(center, r), Color { a, ..color });
        }
    }
}

impl<Message> canvas::Program<Message> for AmbientBg {
    type State = AmbientBgState;

    fn update(
        &self,
        state: &mut Self::State,
        _event: &canvas::Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        if state.last_palette != Some(self.palette)
            || (self.energy - state.last_energy).abs() > 0.08
        {
            state.last_palette = Some(self.palette);
            state.last_energy = self.energy;
            state.cache.clear();
        }
        None
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let geom = state.cache.draw(renderer, bounds.size(), |frame| {
            frame.fill_rectangle(Point::ORIGIN, bounds.size(), BG_BASE);

            let w = bounds.width.max(1.0);
            let h = bounds.height.max(1.0);
            let span = w.max(h);

            // Full-window atmospheric gradient so the entire app adapts cohesively to cover colors
            let wash = Gradient::Linear(
                canvas::gradient::Linear::new(Point::new(0.0, 0.0), Point::new(w * 0.85, h))
                    .add_stop(
                        0.0,
                        Color {
                            a: 0.34,
                            ..self.palette.primary
                        },
                    )
                    .add_stop(
                        0.50,
                        Color {
                            a: 0.20,
                            ..self.palette.secondary
                        },
                    )
                    .add_stop(
                        1.0,
                        Color {
                            a: 0.14,
                            ..self.palette.primary
                        },
                    ),
            );
            frame.fill_rectangle(Point::ORIGIN, bounds.size(), wash);

            let e = self.energy.clamp(0.0, 1.0);
            let r_scale = 1.0 + e * 0.12;
            let a_boost = e * 0.09;

            draw_radial_bloom(
                frame,
                Point::new(w * 0.28, h * 0.18),
                span * 0.62 * r_scale,
                self.palette.primary,
                0.36 + a_boost,
            );
            draw_radial_bloom(
                frame,
                Point::new(w * 0.78, h * 0.42),
                span * 0.54 * r_scale,
                self.palette.secondary,
                0.28 + a_boost * 0.85,
            );
            draw_radial_bloom(
                frame,
                Point::new(w * 0.45, h * 0.92),
                span * 0.52 * r_scale,
                self.palette.primary,
                0.24 + a_boost * 0.7,
            );
        });

        vec![geom]
    }
}

pub fn view<'a, Message: 'a>(palette: AmbientPalette, energy: f32) -> Element<'a, Message> {
    Canvas::new(AmbientBg {
        palette,
        energy: energy.clamp(0.0, 1.0),
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
