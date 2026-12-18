use liveventas_domain::billing::QuotaUsage;

#[test]
fn quotas_show_the_real_usage_even_when_the_plan_limit_is_lower() {
    let cases = [
        (0, 30, 30),
        (29, 30, 1),
        (30, 30, 0),
        (31, 30, 0),
        (i64::MAX, 0, 0),
    ];
    for (used, limit, remaining) in cases {
        let quota = QuotaUsage::new(used, limit).unwrap();
        assert_eq!(quota.used(), used);
        assert_eq!(quota.limit(), limit);
        assert_eq!(quota.remaining(), remaining);
    }
    assert!(QuotaUsage::new(-1, 20).is_none());
    assert!(QuotaUsage::new(0, -20).is_none());
}
