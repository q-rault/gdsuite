extends GutTest

var service


func before_each():
	service = double(ScoreService).new()


func test_finish_saves_the_score():
	stub(service, "save_score").to_return(true)
	var session := GameSession.new("ada", service)
	session.add_points(40)
	assert_true(session.finish())
	assert_called(service, "save_score", ["ada", 40])
	assert_call_count(service, "save_score", 1)


func test_no_save_without_points():
	var session := GameSession.new("ada", service)
	assert_false(session.finish())
	assert_not_called(service, "save_score")


func test_new_record():
	stub(service, "high_score").to_return(100)
	var session := GameSession.new("ada", service)
	session.add_points(150)
	assert_true(session.is_new_record())


func test_not_a_record():
	stub(service, "high_score").to_return(100)
	var session := GameSession.new("ada", service)
	session.add_points(50)
	assert_false(session.is_new_record())


func test_must_fail_wrong_arguments():
	stub(service, "save_score").to_return(true)
	var session := GameSession.new("ada", service)
	session.add_points(40)
	session.finish()
	assert_called(service, "save_score", ["bob", 40])
