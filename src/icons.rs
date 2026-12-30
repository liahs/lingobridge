//! Line icons drawn on a 24 × 24 grid, so they share one weight and follow the theme.

use eframe::egui::{pos2, Color32, Painter, Pos2, Rect, Shape, Stroke};
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Sun,
    Moon,
    Subtitles,
    Window,
    Play,
    Stop,
    Refresh,
    Trash,
    Download,
    Speaker,
    Headphones,
    Mic,
}

/// Points along a circle; angles in turns, clockwise from three o'clock.
fn arc(cx: f32, cy: f32, r: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
    (0..=24)
        .map(|i| {
            let a = (from + (to - from) * i as f32 / 24.0) * TAU;
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let scale = rect.width().min(rect.height()) / 24.0;
    let origin = rect.center() - eframe::egui::vec2(12.0, 12.0) * scale;
    let at = |&(x, y): &(f32, f32)| -> Pos2 { pos2(origin.x + x * scale, origin.y + y * scale) };
    let stroke = Stroke::new((1.9 * scale).max(1.3), color);
    // A point repeated where two arcs meet would make a spike.
    let path = |points: &[(f32, f32)], closed: bool| {
        let mut p: Vec<Pos2> = points.iter().map(at).collect();
        p.dedup_by(|a, b| a.distance(*b) < 0.1);
        if closed && p.len() > 1 && p[0].distance(p[p.len() - 1]) < 0.1 {
            p.pop();
        }
        p
    };
    let line = |points: &[(f32, f32)]| {
        painter.add(Shape::line(path(points, false), stroke));
    };
    let outline = |points: &[(f32, f32)]| {
        painter.add(Shape::closed_line(path(points, true), stroke));
    };
    let solid = |points: &[(f32, f32)]| {
        painter.add(Shape::convex_polygon(
            points.iter().map(at).collect(),
            color,
            Stroke::NONE,
        ));
    };
    // A rectangle with rounded corners.
    let frame = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32| {
        let mut p = arc(x1 - r, y0 + r, r, 0.75, 1.0);
        p.extend(arc(x1 - r, y1 - r, r, 0.0, 0.25));
        p.extend(arc(x0 + r, y1 - r, r, 0.25, 0.5));
        p.extend(arc(x0 + r, y0 + r, r, 0.5, 0.75));
        outline(&p);
    };

    match icon {
        Icon::Sun => {
            outline(&arc(12.0, 12.0, 4.5, 0.0, 1.0));
            for i in 0..8 {
                let a = i as f32 * TAU / 8.0;
                let (x, y) = (a.cos(), a.sin());
                line(&[
                    (12.0 + 7.5 * x, 12.0 + 7.5 * y),
                    (12.0 + 10.0 * x, 12.0 + 10.0 * y),
                ]);
            }
        }
        Icon::Moon => {
            // The outer edge of the disc, then the bite taken out of it.
            let mut p = arc(12.0, 12.0, 9.0, 0.0, 0.75);
            p.extend(arc(21.0, 3.0, 9.0, 0.5, 0.25));
            outline(&p);
        }
        Icon::Subtitles => {
            frame(3.0, 5.0, 21.0, 19.0, 2.5);
            line(&[(7.0, 15.0), (17.0, 15.0)]);
            line(&[(7.0, 11.5), (11.0, 11.5)]);
        }
        Icon::Window => {
            frame(4.0, 4.0, 20.0, 20.0, 2.5);
            line(&[(4.0, 9.0), (20.0, 9.0)]);
        }
        Icon::Play => solid(&[(8.0, 5.0), (19.0, 12.0), (8.0, 19.0)]),
        Icon::Stop => solid(&[(7.0, 7.0), (17.0, 7.0), (17.0, 17.0), (7.0, 17.0)]),
        Icon::Refresh => {
            line(&arc(12.0, 12.0, 8.0, 0.0, 0.86));
            line(&[(20.0, 4.0), (20.0, 9.0), (15.0, 9.0)]);
        }
        Icon::Trash => {
            line(&[(4.0, 7.0), (20.0, 7.0)]);
            line(&[(9.0, 7.0), (9.0, 4.0), (15.0, 4.0), (15.0, 7.0)]);
            line(&[(6.0, 7.0), (7.0, 20.0), (17.0, 20.0), (18.0, 7.0)]);
            line(&[(10.0, 11.0), (10.0, 16.0)]);
            line(&[(14.0, 11.0), (14.0, 16.0)]);
        }
        Icon::Download => {
            line(&[(12.0, 3.0), (12.0, 15.0)]);
            line(&[(7.0, 10.0), (12.0, 15.0), (17.0, 10.0)]);
            line(&[(4.0, 16.0), (4.0, 20.0), (20.0, 20.0), (20.0, 16.0)]);
        }
        Icon::Speaker => {
            outline(&[
                (3.0, 9.0),
                (7.0, 9.0),
                (12.0, 4.5),
                (12.0, 19.5),
                (7.0, 15.0),
                (3.0, 15.0),
            ]);
            line(&arc(12.0, 12.0, 4.5, -0.13, 0.13));
            line(&arc(12.0, 12.0, 8.5, -0.13, 0.13));
        }
        Icon::Headphones => {
            let mut band = vec![(4.0, 18.0)];
            band.extend(arc(12.0, 12.0, 8.0, 0.5, 1.0));
            band.push((20.0, 18.0));
            line(&band);
            frame(4.0, 13.0, 8.0, 20.0, 1.5);
            frame(16.0, 13.0, 20.0, 20.0, 1.5);
        }
        Icon::Mic => {
            frame(9.0, 3.0, 15.0, 14.0, 3.0);
            line(&arc(12.0, 11.0, 7.0, 0.0, 0.5));
            line(&[(12.0, 18.0), (12.0, 21.0)]);
        }
    }
}
