use rikka_keyframe::Frame;
use rikka_test_property::check;

#[test]
fn offset_saturates_within_the_frame_type() {
    check(
        |source| {
            (
                source.int::<u32>(..),
                source.int::<i64>(..),
                source.int::<i64>(..),
            )
        },
        |(unsigned, signed, by)| {
            let expected = (i128::from(unsigned) + i128::from(by)).clamp(0, i128::from(u32::MAX));
            assert_eq!(i128::from(unsigned.offset(by)), expected);
            let expected = (i128::from(signed) + i128::from(by))
                .clamp(i128::from(i64::MIN), i128::from(i64::MAX));
            assert_eq!(i128::from(signed.offset(by)), expected);
        },
    );
}
