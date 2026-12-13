extends GdUnitTestSuite

# gdUnit4's mock modes. RETURN_DEEP_STUB is declared by gdUnit4 6.2.3 but
# returns defaults, as RETURN_DEFAULTS does.


func test_deep_stub_mock_returns_defaults() -> void:
	var service: ScoreService = mock(ScoreService, RETURN_DEEP_STUB)
	assert_int(service.high_score()).is_equal(0)
	assert_object(service.profile("ada")).is_null()


func test_deep_stub_mock_can_be_stubbed_and_verified() -> void:
	var service: ScoreService = mock(ScoreService, RETURN_DEEP_STUB)
	do_return(42).on(service).high_score()
	assert_int(service.high_score()).is_equal(42)
	verify(service, 1).high_score()


func test_defaults_mode_returns_defaults() -> void:
	var service: ScoreService = mock(ScoreService, RETURN_DEFAULTS)
	assert_object(service.profile("ada")).is_null()


func test_call_real_func_calls_through_unless_stubbed() -> void:
	var service: ScoreService = mock(ScoreService, CALL_REAL_FUNC)
	assert_str(service.profile("ada").resource_name).is_equal("ada")
	do_return(7).on(service).high_score()
	assert_int(service.high_score()).is_equal(7)


func test_must_fail_deep_stub_returns_no_object() -> void:
	var service: ScoreService = mock(ScoreService, RETURN_DEEP_STUB)
	assert_object(service.profile("ada")).is_not_null()
