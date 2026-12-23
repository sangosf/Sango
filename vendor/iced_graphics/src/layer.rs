//! Draw and stack layers of graphical primitives.
use crate::core::{Rectangle, Transformation};

/// A layer of graphical primitives.
///
/// Layers normally dictate a set of primitives that are
/// rendered in a specific order.
pub trait Layer: Default {
    /// Creates a new [`Layer`] with the given bounds.
    fn with_bounds(bounds: Rectangle) -> Self;

    /// Returns the current bounds of the [`Layer`].
    fn bounds(&self) -> Rectangle;

    /// Flushes and settles any pending group of primitives in the [`Layer`].
    ///
    /// This will be called when a [`Layer`] is finished. It allows layers to efficiently
    /// record primitives together and defer grouping until the end.
    fn flush(&mut self);

    /// Resizes the [`Layer`] to the given bounds.
    fn resize(&mut self, bounds: Rectangle);

    /// Clears all the layers contents and resets its bounds.
    fn reset(&mut self);

    /// Returns the start level of the [`Layer`].
    ///
    /// A level is a "sublayer" index inside of a [`Layer`].
    ///
    /// A [`Layer`] may draw multiple primitive types in a certain order.
    /// The level represents the lowest index of the primitive types it
    /// contains.
    ///
    /// Two layers A and B can therefore be merged if they have the same bounds,
    /// and the end level of A is lower or equal than the start level of B.
    fn start(&self) -> usize;

    /// Returns the end level of the [`Layer`].
    fn end(&self) -> usize;

    /// Merges a [`Layer`] with the current one.
    fn merge(&mut self, _layer: &mut Self);

    /// Sango: the rounded rectangles the [`Layer`]'s quads are cut to
    /// (see [`Roundings`]).
    fn rounding(&self) -> Roundings {
        [None; 2]
    }

    /// Sango: sets the [`Layer`]'s rounded cuts (see [`Layer::rounding`]).
    fn set_rounding(&mut self, _rounding: Roundings) {}
}

/// Sango: the rounded rectangles a layer's quads are cut to, all of them:
/// the outermost (a scroll area's view) and the innermost (a frame in
/// it). A cut inside two others replaces the inner one.
pub type Roundings = [Option<Rounding>; 2];

/// Sango: a rounded rectangle a layer's quads are cut to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rounding {
    /// The rectangle: for a frame, the inside of its border line.
    pub bounds: Rectangle,
    /// Its corner radii (top left, top right, bottom right, bottom left).
    pub radii: [f32; 4],
    /// The width of a frame's border line, around `bounds`; 0 for a cut
    /// that is not a frame's (a scroll area's view).
    pub line: f32,
    /// The size of a screen pixel, for a frame; 0 for a cut that is not a
    /// frame's.
    pub pixel: f32,
}

/// Sango: the widest bar [`Rounding::fit`] moves instead of squeezing, as
/// a line less would show.
const THIN: f32 = 8.0;

/// Sango: further than any shadow goes (see [`Rounding::glow`]).
const FAR: f32 = 1000.0;

impl Rounding {
    /// How far outside an edge of `bounds` a quad's side still runs along
    /// it: a frame's border line, a pixel the frame and the row can round
    /// apart, and half a unit, as a list scrolls by whole ones.
    fn reach(&self) -> f32 {
        if self.pixel > 0.0 {
            self.line + self.pixel + 0.5
        } else {
            0.0
        }
    }

    /// The cut where `transformation` puts it. A frame comes as its outer
    /// bounds and radii (see [`round_next_layer`]), and its cut is the
    /// inside of its border line, on whole screen pixels as the frame
    /// itself is drawn, also while it slides.
    fn placed(self, transformation: Transformation) -> Self {
        let scale = transformation.scale_factor();
        let bounds = self.bounds * transformation;

        if self.pixel <= 0.0 {
            return Self {
                bounds,
                radii: self.radii.map(|r| r * scale),
                line: self.line * scale,
                pixel: self.pixel,
            };
        }

        let whole = |v: f32| (v / self.pixel + 0.001).round() * self.pixel;
        let line = whole(self.line * scale);
        let (left, top) = (whole(bounds.x) + line, whole(bounds.y) + line);
        let right = whole(bounds.x + bounds.width) - line;
        let bottom = whole(bounds.y + bounds.height) - line;

        Self {
            bounds: Rectangle {
                x: left,
                y: top,
                width: (right - left).max(0.0),
                height: (bottom - top).max(0.0),
            },
            radii: self.radii.map(|r| (r * scale - line).max(0.0)),
            line,
            pixel: self.pixel,
        }
    }

    /// Where a quad in the frame is drawn, and its corner radii.
    ///
    /// A list row runs the frame's full width, so its sides lie under the
    /// frame's border line, which the cut keeps clear. Only cut, a row
    /// with an outline of its own loses its left and right lines and reads
    /// as two lines instead of a box. So a side running along the line is
    /// drawn just inside it, and a corner in the frame's corner is rounded
    /// like it. A side further out (a row scrolled half out of view) stays
    /// put, and is cut; one inside the frame has nothing to keep clear of.
    pub fn fit(
        &self,
        bounds: Rectangle,
        radii: [f32; 4],
    ) -> (Rectangle, [f32; 4]) {
        // Left, top, right, bottom.
        let sides = |r: Rectangle| [r.x, r.y, r.x + r.width, r.y + r.height];
        let (edges, quad) = (sides(self.bounds), sides(bounds));
        let along: [bool; 4] = std::array::from_fn(|i| {
            let outside = if i < 2 {
                edges[i] - quad[i]
            } else {
                quad[i] - edges[i]
            };
            // Half a pixel inside still rounds onto the edge.
            self.pixel > 0.0
                && outside >= -0.51 * self.pixel
                && outside <= self.reach()
        });

        if !along.contains(&true) {
            return (bounds, radii);
        }

        let [mut left, top, mut right, bottom] = std::array::from_fn(|i| {
            if !along[i] {
                quad[i]
            } else if i < 2 {
                quad[i].max(edges[i])
            } else {
                quad[i].min(edges[i])
            }
        });

        // A thin upright bar down one side of the frame (the color stripe
        // of a card's class) moves inside instead, as wide as it was.
        if bounds.width <= THIN && bounds.height > THIN {
            match (along[0], along[2]) {
                (true, false) => right += left - quad[0],
                (false, true) => left += right - quad[2],
                _ => {}
            }
        }

        // The two sides that meet in each corner.
        let corners = [(0, 1), (2, 1), (2, 3), (0, 3)];

        (
            Rectangle {
                x: left,
                y: top,
                width: (right - left).max(0.0),
                height: (bottom - top).max(0.0),
            },
            std::array::from_fn(|i| {
                if along[corners[i].0] && along[corners[i].1] {
                    radii[i].max(self.radii[i])
                } else {
                    radii[i]
                }
            }),
        )
    }

    /// How far past the cut the shadows of a layer with these `bounds`
    /// show. A hovered row's glow goes out past the frame it is in, but
    /// ends with the frame's border line in a list that scrolls, whose
    /// view ends there.
    pub fn glow(&self, bounds: Rectangle) -> f32 {
        if self.pixel > 0.0
            && !bounds.is_within(&self.bounds.expand(self.reach()))
        {
            FAR
        } else {
            self.line
        }
    }
}

thread_local! {
    static NEXT_ROUNDING: std::cell::Cell<Option<Rounding>> =
        const { std::cell::Cell::new(None) };
}

/// Sango: the next layer pushed (the next `with_layer`) also cuts its
/// quads, and those of every layer inside it, to `rounding`, so square
/// rows in a rounded frame leave its corners round and its border line
/// clear. A quad running along the line is drawn inside it, whole (see
/// [`Rounding::fit`]). Text and pictures are cut to the square bounds;
/// shadows may go past them (see [`Rounding::glow`]). A frame (`pixel`
/// above 0) is given by its outer bounds and radii; the cut is the inside
/// of its line.
pub fn round_next_layer(rounding: Rounding) {
    NEXT_ROUNDING.with(|next| next.set(Some(rounding)));
}

/// A stack of layers used for drawing.
#[derive(Debug)]
pub struct Stack<T: Layer> {
    layers: Vec<T>,
    transformations: Vec<Transformation>,
    previous: Vec<usize>,
    current: usize,
    active_count: usize,
}

impl<T: Layer> Stack<T> {
    /// Creates a new empty [`Stack`].
    pub fn new() -> Self {
        Self {
            layers: vec![T::default()],
            transformations: vec![Transformation::IDENTITY],
            previous: vec![],
            current: 0,
            active_count: 1,
        }
    }

    /// Returns a mutable reference to the current [`Layer`] of the [`Stack`], together with
    /// the current [`Transformation`].
    #[inline]
    pub fn current_mut(&mut self) -> (&mut T, Transformation) {
        let transformation = self.transformation();

        (&mut self.layers[self.current], transformation)
    }

    /// Returns the current [`Transformation`] of the [`Stack`].
    #[inline]
    pub fn transformation(&self) -> Transformation {
        self.transformations.last().copied().unwrap()
    }

    /// Pushes a new clipping region in the [`Stack`]; creating a new layer in the
    /// process.
    pub fn push_clip(&mut self, bounds: Rectangle) {
        // Sango: a layer keeps the rounded cut of the one it is in, unless
        // it brings its own.
        let transformation = self.transformation();
        let parent = self.layers[self.current].rounding();
        let rounding = match NEXT_ROUNDING.with(std::cell::Cell::take) {
            Some(rounding) => {
                let new = Some(rounding.placed(transformation));
                match parent[0] {
                    None => [new, None],
                    outer => [outer, new],
                }
            }
            None => parent,
        };

        self.previous.push(self.current);

        self.current = self.active_count;
        self.active_count += 1;

        let bounds = bounds * transformation;

        if self.current == self.layers.len() {
            self.layers.push(T::with_bounds(bounds));
        } else {
            self.layers[self.current].resize(bounds);
        }

        self.layers[self.current].set_rounding(rounding);
    }

    /// Pops the current clipping region from the [`Stack`] and restores the previous one.
    ///
    /// The current layer will be recorded for drawing.
    pub fn pop_clip(&mut self) {
        self.flush();

        self.current = self.previous.pop().unwrap();
    }

    /// Pushes a new [`Transformation`] in the [`Stack`].
    ///
    /// Future drawing operations will be affected by this new [`Transformation`] until
    /// it is popped using [`pop_transformation`].
    ///
    /// [`pop_transformation`]: Self::pop_transformation
    pub fn push_transformation(&mut self, transformation: Transformation) {
        self.transformations
            .push(self.transformation() * transformation);
    }

    /// Pops the current [`Transformation`] in the [`Stack`].
    pub fn pop_transformation(&mut self) {
        let _ = self.transformations.pop();
    }

    /// Returns an iterator over immutable references to the layers in the [`Stack`].
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.layers[..self.active_count].iter()
    }

    /// Returns the slice of layers in the [`Stack`].
    pub fn as_slice(&self) -> &[T] {
        &self.layers[..self.active_count]
    }

    /// Flushes and settles any primitives in the [`Stack`].
    pub fn flush(&mut self) {
        self.layers[self.current].flush();
    }

    /// Performs layer merging wherever possible.
    ///
    /// Flushes and settles any primitives in the [`Stack`].
    pub fn merge(&mut self) {
        self.flush();

        // These are the layers left to process
        let mut left = self.active_count;

        // There must be at least 2 or more layers to merge
        while left > 1 {
            // We set our target as the topmost layer left to process
            let mut current = left - 1;
            let mut target = &self.layers[current];
            let mut target_start = target.start();
            let mut target_index = current;

            // We scan downwards for a contiguous block of mergeable layer candidates
            // Sango: upstream's fix (iced master). 0.14.0 kept `current`
            // one above the candidate, so with an empty layer between two
            // mergeable ones it merged into the empty layer and its clip
            // bounds, never compared: a pick list's menu over a scrolling
            // tab body was clipped to that body's scrollbar layer.
            while current > 0 {
                current -= 1;

                let candidate = &self.layers[current];
                let start = candidate.start();
                let end = candidate.end();

                // We skip empty layers
                if end == 0 {
                    continue;
                }

                // Candidate can be merged if primitive sublayers do not overlap with
                // previous targets and the clipping bounds match
                if end > target_start
                    || candidate.bounds() != target.bounds()
                    || candidate.rounding() != target.rounding()
                {
                    break;
                }

                // Candidate is not empty and can be merged into
                target = candidate;
                target_start = start;
                target_index = current;
            }

            // We merge all the layers scanned into the target
            //
            // Since we use `target_index` instead of `current`, we
            // deliberately avoid merging into empty layers.
            //
            // If no candidates were mergeable, this is a no-op.
            let (head, tail) = self.layers.split_at_mut(target_index + 1);
            let layer = &mut head[target_index];

            for middle in &mut tail[0..left - target_index - 1] {
                layer.merge(middle);
            }

            // Empty layers found after the target can be skipped
            left = current;
        }
    }

    /// Clears the layers of the [`Stack`], allowing reuse.
    ///
    /// It resizes the base layer bounds to the `new_bounds`.
    ///
    /// This will normally keep layer allocations for future drawing operations.
    pub fn reset(&mut self, new_bounds: Rectangle) {
        for layer in self.layers[..self.active_count].iter_mut() {
            layer.reset();
        }

        self.layers[0].resize(new_bounds);
        self.layers[0].set_rounding([None; 2]);
        self.current = 0;
        self.active_count = 1;
        self.previous.clear();
    }
}

impl<T: Layer> Default for Stack<T> {
    fn default() -> Self {
        Self::new()
    }
}
