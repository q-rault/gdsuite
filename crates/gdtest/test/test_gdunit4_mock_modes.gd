extends "res://addons/gdtest/gdunit4_compat.gd"

# gdUnit4's `mock(klass, mode)`. gdUnit4 6.2.3 declares RETURN_DEEP_STUB but
# does not implement it: the mock returns defaults, as RETURN_DEFAULTS does.

const ProfileService := preload("res://test/support/profile_service.gd")

func test_default_mode_returns_defaults() -> void:
	var service: Object = mock(ProfileService)
	assert_object(service.profile("ada")).is_null()
	assert_int(service.score()).is_equal(0)

func test_deep_stub_mode_returns_defaults_like_gdunit4() -> void:
	var service: Object = mock(ProfileService, RETURN_DEEP_STUB)
	assert_object(service.profile("ada")).is_null()
	do_return(5).on(service).score()
	assert_int(service.score()).is_equal(5)
	verify(service, 1).score()

func test_call_real_func_calls_through_unless_stubbed() -> void:
	var service: Object = mock(ProfileService, CALL_REAL_FUNC)
	assert_str(service.profile("ada").resource_name).is_equal("ada")
	assert_int(service.score()).is_equal(10)
	do_return(3).on(service).score()
	assert_int(service.score()).is_equal(3)

func test_bool_second_argument_is_still_auto_free() -> void:
	var service: Object = mock(ProfileService, false)
	assert_int(service.score()).is_equal(0)
	service = null
