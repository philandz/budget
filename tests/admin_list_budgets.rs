//! The platform-wide budget list used by the admin console must run against the real schema.
//! It once selected `invest_assets.current_value`, a column that no longer exists, so the whole
//! admin budgets page (and the dashboard count) answered 500.
//!
//! Run with: DATABASE_URL=... cargo test --test admin_list_budgets -- --ignored --nocapture

use budget::manager::repository::BudgetRepository;

#[tokio::test]
#[ignore = "needs a migrated database (DATABASE_URL)"]
async fn admin_list_runs_against_the_current_schema() {
    let repo = BudgetRepository::test_only_default_pool().await;

    let (rows, total) = repo
        .list_budgets_admin("", "", "", 1, 5)
        .await
        .expect("admin list must not reference columns that do not exist");

    assert!(rows.len() as i32 <= total.max(5));
    assert!(rows.len() <= 5);

    // Filters go through the same statement.
    repo.list_budgets_admin("no-such-org", "standard", "x", 1, 5)
        .await
        .expect("filtered admin list must run");
}
