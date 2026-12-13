extends GutTest

# GUT's error tracking: push_error(), push_warning() and engine errors.

var parser: SettingsParser


func before_each():
	parser = SettingsParser.new()


func test_bad_volume_pushes_an_error():
	assert_eq(parser.parse_volume("loud"), 0)
	assert_push_error("invalid volume")


func test_loud_volume_warns():
	assert_eq(parser.parse_volume("150"), 100)
	assert_push_warning("clamped to 100")
	assert_push_warning_count(1)


func test_good_volume_logs_nothing():
	assert_eq(parser.parse_volume("40"), 40)
	assert_push_error_count(0)
	assert_push_warning_count(0)
	assert_engine_error_count(0)


func test_each_bad_value_is_an_error():
	parser.parse_volume("loud")
	parser.parse_volume("")
	assert_push_error_count(2)


func test_zero_per_page_is_an_engine_error():
	parser.page_count(10, 0)
	assert_engine_error("division by zero")


func test_engine_errors_are_counted():
	parser.page_count(10, 0)
	parser.page_count(3, 0)
	assert_engine_error_count(2)


func test_errors_can_be_inspected():
	parser.parse_volume("loud")
	var errors = get_errors()
	assert_eq(errors.size(), 1)
	assert_true(errors[0].is_push_error())
	errors[0].handled = true


func test_must_fail_expected_error_not_logged():
	parser.parse_volume("40")
	assert_push_error("invalid volume")


func test_must_fail_wrong_engine_error_count():
	parser.page_count(10, 0)
	assert_engine_error_count(2)
