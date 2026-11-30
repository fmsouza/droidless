use super::*;

#[test]
fn fill_continues_the_count_when_called_twice() {
    // Arrange
    let random = SequenceRandom::new();
    let mut first = [0xff_u8; 3];
    let mut second = [0xff_u8; 2];
    // Act
    let a = random.fill(&mut first);
    let b = random.fill(&mut second);
    // Assert
    assert!(a.is_ok() && b.is_ok());
    assert_eq!(first, [0, 1, 2]);
    assert_eq!(second, [3, 4]);
}
