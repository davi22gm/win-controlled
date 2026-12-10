//! O cursor do controle: quanto anda e como é desenhado.

/// Pixels por segundo com o analógico no fundo, em escala 100%.
const SPEED: f32 = 1700.;
const DEAD_ZONE: f32 = 0.12;
/// Em quanto tempo a velocidade alcança a pedida; tira os trancos do analógico.
const SMOOTHING: f32 = 0.035;

/// Folga maior que a do cursor: rolar sem querer atrapalha mais.
const SCROLL_DEAD_ZONE: f32 = 0.2;
/// Unidades da roda por segundo no fundo; 120 são um dente dela.
const SCROLL_SPEED: f32 = 1800.;

/// A velocidade da rolagem escolhida pelo usuário, em % da original.
pub const DEFAULT_SCROLL_SPEED: u8 = 100;
pub const MIN_SCROLL_SPEED: u8 = 25;
pub const MAX_SCROLL_SPEED: u8 = 250;
const SCROLL_SPEED_STEP: u8 = 25;

/// A velocidade um passo acima ou abaixo, sem sair dos limites.
pub fn step_scroll_speed(speed: u8, faster: bool) -> u8 {
    let next = if faster {
        speed.saturating_add(SCROLL_SPEED_STEP)
    } else {
        speed.saturating_sub(SCROLL_SPEED_STEP)
    };
    next.clamp(MIN_SCROLL_SPEED, MAX_SCROLL_SPEED)
}

/// Se o analógico saiu do centro o bastante para mover o cursor.
pub fn moves(x: f32, y: f32) -> bool {
    x.hypot(y) > DEAD_ZONE
}

/// Quanto a roda gira em `seconds` com o analógico em `y`, na velocidade
/// `speed` (%); positivo para cima.
pub fn scroll(y: f32, seconds: f32, speed: u8) -> f32 {
    let speed = f32::from(speed.clamp(MIN_SCROLL_SPEED, MAX_SCROLL_SPEED)) / 100.;
    if y.abs() <= SCROLL_DEAD_ZONE {
        return 0.;
    }
    let travel = ((y.abs() - SCROLL_DEAD_ZONE) / (1. - SCROLL_DEAD_ZONE)).min(1.);
    (0.2 * travel + 0.8 * travel * travel) * SCROLL_SPEED * speed * seconds * y.signum()
}

/// A velocidade que o analógico pede, em pixels por segundo: devagar perto do
/// centro, para mirar, e rápida no fundo. O eixo vertical da tela cresce para
/// baixo.
fn wanted(x: f32, y: f32) -> (f32, f32) {
    let length = x.hypot(y);
    if length <= DEAD_ZONE {
        return (0., 0.);
    }
    let travel = ((length - DEAD_ZONE) / (1. - DEAD_ZONE)).min(1.);
    // Uma parte linear mantém o começo do curso utilizável.
    let speed = (0.2 * travel + 0.8 * travel * travel * travel) * SPEED;
    (x / length * speed, -y / length * speed)
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Motion {
    velocity: (f32, f32),
    /// Fração de pixel ainda não andada.
    remainder: (f32, f32),
}

impl Motion {
    /// Os pixels inteiros a andar depois de `seconds` com o analógico em
    /// (`x`, `y`), numa tela de escala `scale`.
    pub fn step(&mut self, x: f32, y: f32, seconds: f32, scale: f32) -> (i32, i32) {
        let target = wanted(x, y);
        if target == (0., 0.) {
            // Soltar para na hora, sem escorregar.
            *self = Self::default();
            return (0, 0);
        }
        let blend = 1. - (-seconds / SMOOTHING).exp();
        self.velocity.0 += (target.0 - self.velocity.0) * blend;
        self.velocity.1 += (target.1 - self.velocity.1) * blend;
        self.remainder.0 += self.velocity.0 * scale * seconds;
        self.remainder.1 += self.velocity.1 * scale * seconds;
        let whole = (self.remainder.0.trunc(), self.remainder.1.trunc());
        self.remainder.0 -= whole.0;
        self.remainder.1 -= whole.1;
        (whole.0 as i32, whole.1 as i32)
    }
}

/// O desenho numa grade de 32 unidades: uma seta em ponta de flecha.
const ARROW: [(f32, f32); 4] = [(5., 4.), (25.5, 13.), (15.5, 15.5), (12.5, 25.5)];
const GRID: f32 = 32.;
const ROUND: f32 = 1.6;
const BORDER: f32 = 1.9;
/// A ponta, onde o clique acontece, na mesma grade.
const TIP: (f32, f32) = (3.6, 2.8);

/// A distância de `point` à borda do polígono, negativa por dentro.
fn distance(point: (f32, f32)) -> f32 {
    let mut nearest = f32::MAX;
    let mut inside = false;
    for (index, &a) in ARROW.iter().enumerate() {
        let b = ARROW[(index + 1) % ARROW.len()];
        let edge = (b.0 - a.0, b.1 - a.1);
        let to = (point.0 - a.0, point.1 - a.1);
        let along =
            ((to.0 * edge.0 + to.1 * edge.1) / (edge.0 * edge.0 + edge.1 * edge.1)).clamp(0., 1.);
        nearest = nearest.min((to.0 - edge.0 * along).hypot(to.1 - edge.1 * along));
        if (a.1 > point.1) != (b.1 > point.1) && point.0 < a.0 + edge.0 * (point.1 - a.1) / edge.1 {
            inside = !inside;
        }
    }
    if inside { -nearest } else { nearest }
}

/// A imagem do cursor com `size` pixels de lado, em BGRA com transparência
/// simples (as cores não são multiplicadas por ela), como o Windows espera num
/// cursor, de cima para baixo; e a posição da ponta. `light` é a
/// variação usada sobre o que é clicável.
pub fn image(size: u32, light: bool) -> (Vec<u8>, (u32, u32)) {
    let unit = GRID / size as f32;
    let (top, bottom): ([f32; 3], [f32; 3]) = if light {
        ([190., 214., 255.], [110., 150., 240.])
    } else {
        ([122., 162., 247.], [47., 95., 208.])
    };
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for row in 0..size {
        for column in 0..size {
            let at = ((column as f32 + 0.5) * unit, (row as f32 + 0.5) * unit);
            // Quanto do pixel fica abaixo de uma distância, para suavizar.
            let cover = |distance: f32| (0.5 - distance / unit).clamp(0., 1.);
            let shape = distance(at) - ROUND;
            let (outer, inner) = (cover(shape), cover(shape + BORDER));
            // A sombra é a mesma forma, abaixo e esmaecida.
            let shade = distance((at.0 - 0.6, at.1 - 1.8)) - ROUND;
            let shadow = 0.38 * (1. - (shade / 3.).clamp(0., 1.)) * (1. - outer);
            let mix = (at.1 / GRID).clamp(0., 1.);
            let alpha = outer + shadow;
            let channel = |index: usize| {
                let fill = top[index] + (bottom[index] - top[index]) * mix;
                // Borda branca em volta do preenchimento.
                // A sombra, preta, só entra na transparência.
                (255. * (outer - inner) + fill * inner) / alpha.max(f32::EPSILON)
            };
            pixels.extend([
                channel(2) as u8,
                channel(1) as u8,
                channel(0) as u8,
                (alpha * 255.) as u8,
            ]);
        }
    }
    let tip = |value: f32| (value / unit).round() as u32;
    (pixels, (tip(TIP.0), tip(TIP.1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rests_in_the_dead_zone_speeds_up_and_stops_at_once() {
        let mut motion = Motion::default();
        assert_eq!(motion.step(0.08, 0.08, 1., 1.), (0, 0));
        let total = |x: f32| {
            let mut motion = Motion::default();
            (0..250)
                .map(|_| motion.step(x, 0., 0.004, 1.).0)
                .sum::<i32>()
        };
        assert!(total(0.35) > 0 && total(1.) > total(0.35) * 8);
        assert!(motion.step(0., 1., 0.05, 1.).1 < 0);
        assert_eq!(motion.step(0., 0., 0.05, 1.), (0, 0));
    }

    #[test]
    fn the_wheel_follows_the_stick_and_rests_in_the_middle() {
        let at = |y| scroll(y, 1., DEFAULT_SCROLL_SPEED);
        assert_eq!(at(0.15), 0.);
        assert!(at(1.) > at(0.5) && at(0.5) > 0.);
        assert_eq!(at(-1.), -at(1.));
        assert_eq!(scroll(1., 1., 200), 2. * at(1.));
    }

    #[test]
    fn the_scroll_speed_steps_stay_in_range() {
        assert_eq!(step_scroll_speed(DEFAULT_SCROLL_SPEED, true), 125);
        assert_eq!(step_scroll_speed(MIN_SCROLL_SPEED, false), MIN_SCROLL_SPEED);
        assert_eq!(step_scroll_speed(MAX_SCROLL_SPEED, true), MAX_SCROLL_SPEED);
    }

    #[test]
    fn small_movements_add_up_to_whole_pixels() {
        let mut motion = Motion::default();
        let walked: i32 = (0..500).map(|_| motion.step(0.2, 0., 0.004, 1.).0).sum();
        assert!(walked > 10, "{walked}");
    }

    #[test]
    fn the_image_has_a_solid_arrow_on_a_clear_background() {
        let (pixels, tip) = image(48, false);
        assert_eq!(pixels.len(), 48 * 48 * 4);
        let alpha = |x: u32, y: u32| pixels[((y * 48 + x) * 4 + 3) as usize];
        assert_eq!(alpha(47, 47), 0);
        assert_eq!(alpha(18, 18), 255);
        assert!(tip.0 < 10 && tip.1 < 10);
    }
}
