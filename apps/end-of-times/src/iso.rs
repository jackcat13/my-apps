//! The isometric projection the art is baked with (`tools/art-rig/eot/scene.py`), so gameplay can
//! measure in metres on the ground while every sprite sits at the screen pixel its bake expects.
//!
//! The ground has two axes, both in metres from the Town center's centre: `u` runs toward
//! screen-right and `v` toward the camera (screen-down). The baking camera looks down 60° from
//! vertical along the ground's diagonal, so a metre across the screen is 32 px, a metre of depth
//! is only 16 px and a metre of height is 32·sin 60° px. The models' own X/Y axes, which the Town
//! center's walls follow, run diagonally across the screen: `u = (X + Y)/√2`, `v = (X − Y)/√2`.
//!
//! Screen positions are Bevy world units, one per pixel, +y up.

use core::f32::consts::SQRT_2;

use bevy::prelude::*;

/// Screen pixels per metre along the ground's `u` axis (screen-right).
pub(crate) const PX_PER_M_ACROSS: f32 = 32.0;
/// Screen pixels per metre along the ground's `v` axis (toward the camera): half of
/// [`PX_PER_M_ACROSS`], the 2:1 of isometric pixel art.
pub(crate) const PX_PER_M_DEEP: f32 = 16.0;
/// Screen pixels per metre of height above the ground.
pub(crate) const PX_PER_M_UP: f32 = 27.712_813;

/// How much nearer the camera a sprite draws per pixel it sits lower on screen. Small enough that
/// the spawn ring's full height stays well between the ground (`world::GROUND_Z`) and the HUD.
const Z_PER_PX: f32 = 0.001;

/// Where something stands on the ground, in metres from the Town center's centre (`x` = `u`,
/// `y` = `v`). The source of truth for anything that moves: [`place_on_screen`] keeps its
/// `Transform` in step, so gameplay never measures in screen pixels.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
#[require(Transform)]
pub(crate) struct GroundPosition(pub(crate) Vec2);

/// Something flat that others stand on, like a farm: drawn at the depth of its rearmost point,
/// `reach_m` behind its centre, so whoever is on it draws over it. At its centre's depth it would
/// hide whoever stands on its back half and tie with whoever stands in its middle, the two then
/// taking turns in front.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub(crate) struct LiesFlat {
    pub(crate) reach_m: f32,
}

/// Moves every [`GroundPosition`] that changed to its screen pixel, at the depth that draws it
/// over whatever stands behind it.
pub(crate) fn place_on_screen(
    mut placed: Query<
        (&GroundPosition, Option<&LiesFlat>, &mut Transform),
        Changed<GroundPosition>,
    >,
) {
    for (ground, flat, mut transform) in &mut placed {
        transform.translation = screen_translation(ground.0);
        if let Some(flat) = flat {
            let rear = ground.0 - Vec2::new(0.0, flat.reach_m);
            transform.translation.z = depth(to_screen(rear).y);
        }
    }
}

/// Where something standing at `ground` (`x` = `u`, `y` = `v`, in metres) is drawn, at its
/// depth. For things that never move, which can be placed once without [`place_on_screen`].
pub(crate) fn screen_translation(ground: Vec2) -> Vec3 {
    let screen = to_screen(ground);
    screen.extend(depth(screen.y))
}

/// Where a ground point (`x` = `u`, `y` = `v`, in metres) is drawn.
pub(crate) const fn to_screen(ground: Vec2) -> Vec2 {
    Vec2::new(ground.x * PX_PER_M_ACROSS, -ground.y * PX_PER_M_DEEP)
}

/// How far a ground point lies from the centre of a square laid out along the models' X/Y axes:
/// `max(|X|, |Y|)`, so every point on such a square's outline, corners included, is the same
/// distance away.
pub(crate) fn square_distance(ground: Vec2) -> f32 {
    (ground.x.abs() + ground.y.abs()) / SQRT_2
}

/// Draw order for something standing at `screen_y`: lower on screen means nearer the camera, so
/// it draws over whatever stands behind it.
pub(crate) fn depth(screen_y: f32) -> f32 {
    -screen_y * Z_PER_PX
}

/// The ground point (`x` = `u`, `y` = `v`, in metres) drawn at a screen position: the inverse of
/// [`to_screen`], for a point on the ground.
pub(crate) fn to_ground(screen: Vec2) -> Vec2 {
    Vec2::new(screen.x / PX_PER_M_ACROSS, -screen.y / PX_PER_M_DEEP)
}

/// The shape something is drawn as, for telling whether the cursor is on it: a square base laid
/// out along the models' X/Y axes, `half_m` from its centre each way (a diamond on screen), swept
/// straight up by `height_m`. Close to the outline of anything baked standing on such a base.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Silhouette {
    pub(crate) half_m: f32,
    pub(crate) height_m: f32,
}

impl Silhouette {
    /// Whether `offset`, in screen pixels from the base's centre (+y up), falls on the shape.
    pub(crate) fn covers(self, offset: Vec2) -> bool {
        // The diamond's half-height at this column: its corners sit √2 times `half_m` out along
        // the screen's axes.
        let half_height = PX_PER_M_DEEP * (SQRT_2 * self.half_m - offset.x.abs() / PX_PER_M_ACROSS);
        half_height >= 0.0
            && offset.y >= -half_height
            && offset.y <= self.height_m * PX_PER_M_UP + half_height
    }
}

#[cfg(test)]
mod tests {
    use core::f32::consts::SQRT_2;

    use bevy::prelude::*;

    use super::{Silhouette, depth, square_distance, to_ground, to_screen};

    /// `scene.project` for a point on the ground, given in the models' X/Y axes:
    /// sx = (X + Y)·16√2, sy (down) = (X − Y)·8√2.
    fn baked_screen_offset(x: f32, y: f32) -> Vec2 {
        Vec2::new((x + y) * 16.0 * SQRT_2, -(x - y) * 8.0 * SQRT_2)
    }

    #[test]
    fn ground_points_land_where_the_bake_projects_them() {
        for (x, y) in [(1.0, 0.0), (0.0, 1.0), (2.9, -2.9), (-3.0, 0.5)] {
            let ground = Vec2::new((x + y) / SQRT_2, (x - y) / SQRT_2);
            let screen = to_screen(ground);
            assert!(
                screen.distance(baked_screen_offset(x, y)) < 1e-3,
                "for ({x}, {y}): {screen:?}"
            );
        }
    }

    #[test]
    fn every_point_on_a_square_outline_is_the_same_distance_away() {
        let half = 2.9;
        for (x, y) in [(half, 0.0), (half, half), (-half, 1.0), (0.3, -half)] {
            let ground = Vec2::new((x + y) / SQRT_2, (x - y) / SQRT_2);
            assert!(
                (square_distance(ground) - half).abs() < 1e-5,
                "for ({x}, {y})"
            );
        }
    }

    #[test]
    fn lower_on_screen_draws_in_front() {
        assert!(depth(-10.0) > depth(0.0));
        assert!(depth(0.0) > depth(10.0));
    }

    #[test]
    fn a_ground_point_comes_back_from_where_it_is_drawn() {
        let ground = Vec2::new(-12.5, 40.25);
        assert_eq!(to_ground(to_screen(ground)), ground);
    }

    #[test]
    fn a_silhouette_covers_its_base_and_its_height_and_nothing_past_them() {
        let shape = Silhouette {
            half_m: 1.0,
            height_m: 2.0,
        };
        let front = to_screen(Vec2::new(0.0, SQRT_2));
        let right = to_screen(Vec2::new(SQRT_2, 0.0));
        let top = Vec2::new(0.0, 2.0 * super::PX_PER_M_UP - front.y);

        assert!(shape.covers(Vec2::ZERO));
        assert!(shape.covers(front + Vec2::Y));
        assert!(!shape.covers(front - Vec2::Y));
        assert!(shape.covers(right - Vec2::X));
        assert!(!shape.covers(right + Vec2::X));
        assert!(shape.covers(top - Vec2::Y));
        assert!(!shape.covers(top + Vec2::Y));
    }
}
