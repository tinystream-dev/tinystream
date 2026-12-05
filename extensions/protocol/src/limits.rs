// SPDX-License-Identifier: MPL-2.0

//! The limits tinystream keeps extensions to, which the SDK's test host keeps to as well.

use std::time::Duration;

/// How long tinystream waits to hand failed events over again, doubling each time…
pub const FIRST_RETRY: Duration = Duration::from_secs(10);
/// …up to this.
pub const LONGEST_RETRY: Duration = Duration::from_secs(3600);
/// How long events can keep failing before they go on the failed list.
pub const GIVE_UP_AFTER: Duration = Duration::from_secs(24 * 3600);

/// The longest a batch of events can wait.
pub const LONGEST_BATCH: Duration = Duration::from_secs(24 * 3600);

/// How long tinystream waits before handing failed events over again, after `attempts` tries.
pub fn retry_after(attempts: u32) -> Duration {
    FIRST_RETRY.saturating_mul(1 << attempts.min(16)).min(LONGEST_RETRY)
}
