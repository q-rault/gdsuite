extends GdUnitTestSuite

var service: ScoreService


func before_test() -> void:
	service = mock(ScoreService)


func test_finish_saves_the_score() -> void:
	do_return(true).on(service).save_score("ada", 40)
	var session := GameSession.new("ada", service)
	session.add_points(40)
	assert_bool(session.finish()).is_true()
	verify(service, 1).save_score("ada", 40)


func test_no_save_without_points() -> void:
	var session := GameSession.new("ada", service)
	assert_bool(session.finish()).is_false()
	verify_no_interactions(service)


func test_new_record() -> void:
	do_return(100).on(service).high_score()
	var session := GameSession.new("ada", service)
	session.add_points(150)
	assert_bool(session.is_new_record()).is_true()


func test_any_arguments() -> void:
	do_return(true).on(service).save_score(any_string(), any_int())
	var session := GameSession.new("bob", service)
	session.add_points(7)
	assert_bool(session.finish()).is_true()
	verify(service, 1).save_score(any_string(), any_int())


func test_must_fail_wrong_arguments() -> void:
	var session := GameSession.new("ada", service)
	session.add_points(40)
	session.finish()
	verify(service, 1).save_score("bob", 40)
