extends GdUnitTestSuite
# A game's own argument matchers: classes extending GdUnitArgumentMatcher with
# an `is_match(value)` method, used as expected values in asserts and mocks.

var service: ScoreService


class SessionMatcher extends GdUnitArgumentMatcher:
	var _name: String
	var _score: int

	func _init(name: String, score: int) -> void:
		_name = name
		_score = score

	func is_match(value) -> bool:
		return value is GameSession and value.player_name == _name and value.score == _score


class AtLeast extends GdUnitArgumentMatcher:
	var _min: int

	func _init(min_value: int) -> void:
		_min = min_value

	func is_match(value) -> bool:
		return value is int and value >= _min


func before_test() -> void:
	service = mock(ScoreService)


func test_is_equal_asks_the_matcher() -> void:
	var session := GameSession.new("ada", service)
	session.add_points(40)
	assert_object(session).is_equal(SessionMatcher.new("ada", 40))
	assert_object(session).is_not_equal(SessionMatcher.new("ada", 41))


func test_verify_asks_the_matcher() -> void:
	var session := GameSession.new("ada", service)
	session.add_points(40)
	session.finish()
	verify(service, 1).save_score("ada", AtLeast.new(30))
	verify(service, 0).save_score("ada", AtLeast.new(50))


func test_do_return_asks_the_matcher() -> void:
	do_return(true).on(service).save_score("ada", AtLeast.new(10))
	var session := GameSession.new("ada", service)
	session.add_points(40)
	assert_bool(session.finish()).is_true()


func test_must_fail_is_equal_matcher_rejects() -> void:
	var session := GameSession.new("ada", service)
	session.add_points(40)
	assert_object(session).is_equal(SessionMatcher.new("bob", 40))


func test_must_fail_verify_matcher_rejects() -> void:
	var session := GameSession.new("ada", service)
	session.add_points(40)
	session.finish()
	verify(service, 1).save_score("ada", AtLeast.new(50))
