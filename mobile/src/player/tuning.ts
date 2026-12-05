// SPDX-License-Identifier: AGPL-3.0-or-later
// How the player feels: its timings and gesture thresholds, in one place.

/** Controls hide after this long while playing. */
export const IDLE_MS = 3000
/** A tap that isn't followed by another within this long is a single tap. */
export const SINGLE_TAP_MS = 260
/** Taps closer together than this are a double tap; once skipping, each tap within the second one adds more. */
export const DOUBLE_TAP_MS = 300
export const STACK_TAP_MS = 600
/** Skips within this long of each other add up from where the last one was going. */
export const SEEK_STACK_MS = 1000
/** Scrubbing across the whole screen moves this far (but at most the whole video). */
export const SCRUB_SPAN = { min: 60, max: 300 }
/** The levels change over this much of the screen's height. */
export const LEVEL_SPAN = 0.7
export const BRIGHTNESS_DETENT = 0.1
/** Pinching out past this fills the screen; in past `PINCH_FIT` fits the video again. */
export const PINCH_FILL = 1.12
export const PINCH_FIT = 0.88
/** How long the HUD shows what a gesture did. */
export const HUD_MS = 700
/** Paused and left alone this long, the frame recedes. */
export const REST_MS = 2400
/** How long a screenshot's card stays once it's taken, or once it failed. */
export const SHOT_MS = 4000
export const SHOT_FAILED_MS = 6000
/** Seconds after an episode ends before the next one starts on its own. */
export const UP_NEXT_SECONDS = 5
/** Up next shows from this many seconds before the end (or once the credits start). */
export const NEAR_END_SECONDS = 25
