# GUT / gdUnit4 API coverage of gdtest migration

Generated 2026-12-05 16:03 UTC with gdtest 0.2.19.

Upstream versions: gut `v9.7.1`, gdunit4 `v6.2.3`

Deprecated upstream functions are listed but left out of the percentages. "Works" = native + rewritten + supported hooks. "Reported" adds the ones the migrator flags for manual work. Gaps are calls the migrator leaves untouched that gdtest cannot resolve. Checks are by name only: same name does not guarantee same behaviour.

| Framework | Surface | Functions | Native | Rewritten | Hooks | Flagged | Gaps | Works | Reported |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| gut | **all** | 121 | 45 | 10 | 4 | 61 | 1 | 48.8% | 99.2% |
| gut | GutTest | 121 | 45 | 10 | 4 | 61 | 1 | 48.8% | 99.2% |
| gdunit4 | **all** | 315 | 211 | 2 | 4 | 50 | 48 | 68.9% | 84.8% |
| gdunit4 | GdUnitTestSuite | 87 | 62 | 0 | 4 | 21 | 0 | 75.9% | 100.0% |
| gdunit4 | GdUnitArrayAssert | 23 | 15 | 0 | 0 | 2 | 6 | 65.2% | 73.9% |
| gdunit4 | GdUnitBoolAssert | 8 | 6 | 0 | 0 | 2 | 0 | 75.0% | 100.0% |
| gdunit4 | GdUnitDictionaryAssert | 17 | 12 | 0 | 0 | 2 | 3 | 70.6% | 82.4% |
| gdunit4 | GdUnitFailureAssert | 13 | 6 | 0 | 0 | 2 | 5 | 46.2% | 61.5% |
| gdunit4 | GdUnitFileAssert | 10 | 2 | 0 | 0 | 2 | 6 | 20.0% | 40.0% |
| gdunit4 | GdUnitFloatAssert | 18 | 16 | 0 | 0 | 2 | 0 | 88.9% | 100.0% |
| gdunit4 | GdUnitFuncAssert | 9 | 6 | 0 | 0 | 2 | 1 | 66.7% | 88.9% |
| gdunit4 | GdUnitGodotErrorAssert | 10 | 3 | 0 | 0 | 3 | 4 | 30.0% | 60.0% |
| gdunit4 | GdUnitIntAssert | 19 | 17 | 0 | 0 | 2 | 0 | 89.5% | 100.0% |
| gdunit4 | GdUnitObjectAssert | 13 | 9 | 0 | 0 | 2 | 2 | 69.2% | 84.6% |
| gdunit4 | GdUnitResultAssert | 12 | 5 | 0 | 0 | 2 | 5 | 41.7% | 58.3% |
| gdunit4 | GdUnitSignalAssert | 10 | 4 | 0 | 0 | 2 | 4 | 40.0% | 60.0% |
| gdunit4 | GdUnitStringAssert | 17 | 15 | 0 | 0 | 2 | 0 | 88.2% | 100.0% |
| gdunit4 | GdUnitVectorAssert | 13 | 10 | 0 | 0 | 2 | 1 | 76.9% | 92.3% |
| gdunit4 | GdUnitSceneRunner | 36 | 23 | 2 | 0 | 0 | 11 | 69.4% | 69.4% |

## Gaps

| Framework | Surface | Function | Detail |
| --- | --- | --- | --- |
| gdunit4 | GdUnitArrayAssert | `contains_same` | no `contains_same` on Gdunit4Chain; migration report does not mention it |
| gdunit4 | GdUnitArrayAssert | `contains_same_exactly` | no `contains_same_exactly` on Gdunit4Chain; migration report does not mention it |
| gdunit4 | GdUnitArrayAssert | `contains_same_exactly_in_any_order` | no `contains_same_exactly_in_any_order` on Gdunit4Chain; migration report does not mention it |
| gdunit4 | GdUnitArrayAssert | `extract` | no `extract` on Gdunit4Chain; migration report does not mention it |
| gdunit4 | GdUnitArrayAssert | `extractv` | no `extractv` on Gdunit4Chain; migration report does not mention it |
| gdunit4 | GdUnitArrayAssert | `not_contains_same` | no `not_contains_same` on Gdunit4Chain; migration report does not mention it |
| gdunit4 | GdUnitDictionaryAssert | `contains_same_key_value` | no `contains_same_key_value` on Gdunit4Chain; migration report does not mention it |
| gdunit4 | GdUnitDictionaryAssert | `contains_same_keys` | no `contains_same_keys` on Gdunit4Chain; migration report does not mention it |
| gdunit4 | GdUnitDictionaryAssert | `not_contains_same_keys` | no `not_contains_same_keys` on Gdunit4Chain; migration report does not mention it |
| gdunit4 | GdUnitFailureAssert | `has_stack_trace` | no `has_stack_trace` on CompatFailureAssert; migration report does not mention it |
| gdunit4 | GdUnitFailureAssert | `is_equal` | no `is_equal` on CompatFailureAssert; migration report does not mention it |
| gdunit4 | GdUnitFailureAssert | `is_not_equal` | no `is_not_equal` on CompatFailureAssert; migration report does not mention it |
| gdunit4 | GdUnitFailureAssert | `is_not_null` | no `is_not_null` on CompatFailureAssert; migration report does not mention it |
| gdunit4 | GdUnitFailureAssert | `is_null` | no `is_null` on CompatFailureAssert; migration report does not mention it |
| gdunit4 | GdUnitFileAssert | `contains_exactly` | no `contains_exactly` on GdtFileAssert; migration report does not mention it |
| gdunit4 | GdUnitFileAssert | `is_equal` | no `is_equal` on GdtFileAssert; migration report does not mention it |
| gdunit4 | GdUnitFileAssert | `is_not_equal` | no `is_not_equal` on GdtFileAssert; migration report does not mention it |
| gdunit4 | GdUnitFileAssert | `is_not_null` | no `is_not_null` on GdtFileAssert; migration report does not mention it |
| gdunit4 | GdUnitFileAssert | `is_null` | no `is_null` on GdtFileAssert; migration report does not mention it |
| gdunit4 | GdUnitFileAssert | `is_script` | no `is_script` on GdtFileAssert; migration report does not mention it |
| gdunit4 | GdUnitFuncAssert | `wait_until` | no `wait_until` on Gdunit4Chain; migration report does not mention it |
| gdunit4 | GdUnitGodotErrorAssert | `is_equal` | no `is_equal` on CompatErrorAssert; migration report does not mention it |
| gdunit4 | GdUnitGodotErrorAssert | `is_not_equal` | no `is_not_equal` on CompatErrorAssert; migration report does not mention it |
| gdunit4 | GdUnitGodotErrorAssert | `is_not_null` | no `is_not_null` on CompatErrorAssert; migration report does not mention it |
| gdunit4 | GdUnitGodotErrorAssert | `is_null` | no `is_null` on CompatErrorAssert; migration report does not mention it |
| gdunit4 | GdUnitObjectAssert | `is_inheriting` | no `is_inheriting` on Gdunit4Chain; migration report does not mention it |
| gdunit4 | GdUnitObjectAssert | `is_not_inheriting` | no `is_not_inheriting` on Gdunit4Chain; migration report does not mention it |
| gdunit4 | GdUnitResultAssert | `contains_message` | no `contains_message` on Gdunit4Chain; migration report does not mention it |
| gdunit4 | GdUnitResultAssert | `is_error` | no `is_error` on Gdunit4Chain; migration report does not mention it |
| gdunit4 | GdUnitResultAssert | `is_success` | no `is_success` on Gdunit4Chain; migration report does not mention it |
| gdunit4 | GdUnitResultAssert | `is_value` | no `is_value` on Gdunit4Chain; migration report does not mention it |
| gdunit4 | GdUnitResultAssert | `is_warning` | no `is_warning` on Gdunit4Chain; migration report does not mention it |
| gdunit4 | GdUnitSceneRunner | `await_func` | no `await_func` on CompatSceneRunner; migration report does not mention it |
| gdunit4 | GdUnitSceneRunner | `await_func_on` | no `await_func_on` on CompatSceneRunner; migration report does not mention it |
| gdunit4 | GdUnitSceneRunner | `await_input_processed` | no `await_input_processed` on CompatSceneRunner; migration report does not mention it |
| gdunit4 | GdUnitSceneRunner | `await_signal_on` | no `await_signal_on` on CompatSceneRunner; migration report does not mention it |
| gdunit4 | GdUnitSceneRunner | `move_window_to_background` | no `move_window_to_background` on CompatSceneRunner; migration report does not mention it |
| gdunit4 | GdUnitSceneRunner | `move_window_to_foreground` | no `move_window_to_foreground` on CompatSceneRunner; migration report does not mention it |
| gdunit4 | GdUnitSceneRunner | `set_time_factor` | no `set_time_factor` on CompatSceneRunner; migration report does not mention it |
| gdunit4 | GdUnitSceneRunner | `simulate_action_press` | no `simulate_action_press` on CompatSceneRunner; migration report does not mention it |
| gdunit4 | GdUnitSceneRunner | `simulate_mouse_button_press` | no `simulate_mouse_button_press` on CompatSceneRunner; migration report does not mention it |
| gdunit4 | GdUnitSceneRunner | `simulate_until_object_signal` | no `simulate_until_object_signal` on CompatSceneRunner; migration report does not mention it |
| gdunit4 | GdUnitSceneRunner | `simulate_until_signal` | no `simulate_until_signal` on CompatSceneRunner; migration report does not mention it |
| gdunit4 | GdUnitSignalAssert | `is_equal` | no `is_equal` on CompatSignalAssert; migration report does not mention it |
| gdunit4 | GdUnitSignalAssert | `is_not_equal` | no `is_not_equal` on CompatSignalAssert; migration report does not mention it |
| gdunit4 | GdUnitSignalAssert | `is_not_null` | no `is_not_null` on CompatSignalAssert; migration report does not mention it |
| gdunit4 | GdUnitSignalAssert | `is_null` | no `is_null` on CompatSignalAssert; migration report does not mention it |
| gdunit4 | GdUnitVectorAssert | `is_not_between` | no `is_not_between` on Gdunit4Chain; migration report does not mention it |
| gut | GutTest | `should_skip_script` | no `should_skip_script` on GdTest; migration report does not mention it |

## Flagged for manual migration

| Framework | Surface | Function | Detail |
| --- | --- | --- | --- |
| gdunit4 | GdUnitArrayAssert | `append_failure_message` | blocked: Fluent failure-message appends are not supported by the compat layer. |
| gdunit4 | GdUnitArrayAssert | `override_failure_message` | blocked: Fluent failure-message overrides are not supported by the compat layer. |
| gdunit4 | GdUnitBoolAssert | `append_failure_message` | blocked: Fluent failure-message appends are not supported by the compat layer. |
| gdunit4 | GdUnitBoolAssert | `override_failure_message` | blocked: Fluent failure-message overrides are not supported by the compat layer. |
| gdunit4 | GdUnitDictionaryAssert | `append_failure_message` | blocked: Fluent failure-message appends are not supported by the compat layer. |
| gdunit4 | GdUnitDictionaryAssert | `override_failure_message` | blocked: Fluent failure-message overrides are not supported by the compat layer. |
| gdunit4 | GdUnitFailureAssert | `append_failure_message` | blocked: Fluent failure-message appends are not supported by the compat layer. |
| gdunit4 | GdUnitFailureAssert | `override_failure_message` | blocked: Fluent failure-message overrides are not supported by the compat layer. |
| gdunit4 | GdUnitFileAssert | `append_failure_message` | blocked: Fluent failure-message appends are not supported by the compat layer. |
| gdunit4 | GdUnitFileAssert | `override_failure_message` | blocked: Fluent failure-message overrides are not supported by the compat layer. |
| gdunit4 | GdUnitFloatAssert | `append_failure_message` | blocked: Fluent failure-message appends are not supported by the compat layer. |
| gdunit4 | GdUnitFloatAssert | `override_failure_message` | blocked: Fluent failure-message overrides are not supported by the compat layer. |
| gdunit4 | GdUnitFuncAssert | `append_failure_message` | blocked: Fluent failure-message appends are not supported by the compat layer. |
| gdunit4 | GdUnitFuncAssert | `override_failure_message` | blocked: Fluent failure-message overrides are not supported by the compat layer. |
| gdunit4 | GdUnitGodotErrorAssert | `append_failure_message` | blocked: Fluent failure-message appends are not supported by the compat layer. |
| gdunit4 | GdUnitGodotErrorAssert | `is_runtime_error` | manual: gdtest fails a test on any runtime error, even an expected one: remove the check, or the file will not run. |
| gdunit4 | GdUnitGodotErrorAssert | `override_failure_message` | blocked: Fluent failure-message overrides are not supported by the compat layer. |
| gdunit4 | GdUnitIntAssert | `append_failure_message` | blocked: Fluent failure-message appends are not supported by the compat layer. |
| gdunit4 | GdUnitIntAssert | `override_failure_message` | blocked: Fluent failure-message overrides are not supported by the compat layer. |
| gdunit4 | GdUnitObjectAssert | `append_failure_message` | blocked: Fluent failure-message appends are not supported by the compat layer. |
| gdunit4 | GdUnitObjectAssert | `override_failure_message` | blocked: Fluent failure-message overrides are not supported by the compat layer. |
| gdunit4 | GdUnitResultAssert | `append_failure_message` | blocked: Fluent failure-message appends are not supported by the compat layer. |
| gdunit4 | GdUnitResultAssert | `override_failure_message` | blocked: Fluent failure-message overrides are not supported by the compat layer. |
| gdunit4 | GdUnitSignalAssert | `append_failure_message` | blocked: Fluent failure-message appends are not supported by the compat layer. |
| gdunit4 | GdUnitSignalAssert | `override_failure_message` | blocked: Fluent failure-message overrides are not supported by the compat layer. |
| gdunit4 | GdUnitStringAssert | `append_failure_message` | blocked: Fluent failure-message appends are not supported by the compat layer. |
| gdunit4 | GdUnitStringAssert | `override_failure_message` | blocked: Fluent failure-message overrides are not supported by the compat layer. |
| gdunit4 | GdUnitTestSuite | `ResourcePath` | manual: `ResourcePath()` comes from gdUnit4 and gdtest has no equivalent: replace it, or the file will not run. |
| gdunit4 | GdUnitTestSuite | `assert_failure` | manual: assert_failure() runs the assertions, but their failure messages are gdtest's, not gdUnit4's: update has_message(), contains_message() and starts_with_message() to the text gdtest reports. |
| gdunit4 | GdUnitTestSuite | `assert_failure_await` | manual: assert_failure() runs the assertions, but their failure messages are gdtest's, not gdUnit4's: update has_message(), contains_message() and starts_with_message() to the text gdtest reports. |
| gdunit4 | GdUnitTestSuite | `assert_func` | manual: `assert_func()` comes from gdUnit4 and gdtest has no equivalent: replace it, or the file will not run. |
| gdunit4 | GdUnitTestSuite | `assert_not_yet_implemented` | manual: `assert_not_yet_implemented()` comes from gdUnit4 and gdtest has no equivalent: replace it, or the file will not run. |
| gdunit4 | GdUnitTestSuite | `assert_result` | manual: `assert_result()` comes from gdUnit4 and gdtest has no equivalent: replace it, or the file will not run. |
| gdunit4 | GdUnitTestSuite | `clean_temp_dir` | manual: clean_temp_dir() has no safe generic rewrite in v1; convert it manually to delete_temp_dir(name) when the temp dir name is explicit. |
| gdunit4 | GdUnitTestSuite | `collect_orphan_node_details` | manual: `collect_orphan_node_details()` comes from gdUnit4 and gdtest has no equivalent: replace it, or the file will not run. |
| gdunit4 | GdUnitTestSuite | `discard_error_interupted_by_timeout` | manual: `discard_error_interupted_by_timeout()` comes from gdUnit4 and gdtest has no equivalent: replace it, or the file will not run. |
| gdunit4 | GdUnitTestSuite | `error_as_string` | manual: `error_as_string()` comes from gdUnit4 and gdtest has no equivalent: replace it, or the file will not run. |
| gdunit4 | GdUnitTestSuite | `extr` | manual: `extr()` comes from gdUnit4 and gdtest has no equivalent: replace it, or the file will not run. |
| gdunit4 | GdUnitTestSuite | `is_failure` | manual: `is_failure()` comes from gdUnit4 and gdtest has no equivalent: replace it, or the file will not run. |
| gdunit4 | GdUnitTestSuite | `reset` | blocked: reset(mock) has no gdtest equivalent in v1. |
| gdunit4 | GdUnitTestSuite | `resource_as_array` | manual: `resource_as_array()` comes from gdUnit4 and gdtest has no equivalent: replace it, or the file will not run. |
| gdunit4 | GdUnitTestSuite | `resource_as_string` | manual: `resource_as_string()` comes from gdUnit4 and gdtest has no equivalent: replace it, or the file will not run. |
| gdunit4 | GdUnitTestSuite | `resource_as_var` | manual: `resource_as_var()` comes from gdUnit4 and gdtest has no equivalent: replace it, or the file will not run. |
| gdunit4 | GdUnitTestSuite | `restore_project_settings` | manual: `restore_project_settings()` comes from gdUnit4 and gdtest has no equivalent: replace it, or the file will not run. |
| gdunit4 | GdUnitTestSuite | `set_active_test_case` | manual: `set_active_test_case()` comes from gdUnit4 and gdtest has no equivalent: replace it, or the file will not run. |
| gdunit4 | GdUnitTestSuite | `snapshot_project_settings` | manual: `snapshot_project_settings()` comes from gdUnit4 and gdtest has no equivalent: replace it, or the file will not run. |
| gdunit4 | GdUnitTestSuite | `tuple` | blocked: GdUnitTuple-based parameterized tests are not auto-migrated in v1. |
| gdunit4 | GdUnitTestSuite | `verify_no_more_interactions` | blocked: verify_no_more_interactions() has no gdtest equivalent in v1. |
| gdunit4 | GdUnitVectorAssert | `append_failure_message` | blocked: Fluent failure-message appends are not supported by the compat layer. |
| gdunit4 | GdUnitVectorAssert | `override_failure_message` | blocked: Fluent failure-message overrides are not supported by the compat layer. |
| gut | GutTest | `assert_accessors` | manual: `assert_accessors()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_almost_ne` | manual: `assert_almost_ne()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_called_count` | manual: `assert_called_count()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_connected` | manual: `assert_connected()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_eq_deep` | manual: `assert_eq_deep()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_eq_shallow` | manual: `assert_eq_shallow()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_file_does_not_exist` | manual: `assert_file_does_not_exist()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_file_empty` | manual: `assert_file_empty()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_file_exists` | manual: `assert_file_exists()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_file_not_empty` | manual: `assert_file_not_empty()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_freed` | manual: `assert_freed()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_has_method` | manual: `assert_has_method()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_ne_deep` | manual: `assert_ne_deep()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_ne_shallow` | manual: `assert_ne_shallow()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_not_between` | manual: `assert_not_between()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_not_connected` | manual: `assert_not_connected()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_not_freed` | manual: `assert_not_freed()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_not_same` | manual: `assert_not_same()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_not_typeof` | manual: `assert_not_typeof()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_property_with_backing_variable` | manual: `assert_property_with_backing_variable()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_same` | manual: `assert_same()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_set_property` | manual: `assert_set_property()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `assert_typeof` | manual: `assert_typeof()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `clear_signal_watcher` | manual: `clear_signal_watcher()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `compare_deep` | manual: `compare_deep()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `compare_shallow` | manual: `compare_shallow()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `did_wait_timeout` | manual: `did_wait_timeout()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `double` | blocked: Only `double(...).new()` is auto-rewritten in v1. Other double() forms need manual review. |
| gut | GutTest | `double_singleton` | blocked: Singleton doubles need manual migration; no safe gdtest rewrite is applied. |
| gut | GutTest | `get_assert_count` | manual: `get_assert_count()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `get_call_count` | manual: `get_call_count()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `get_call_parameters` | manual: `get_call_parameters()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `get_double_strategy` | manual: `get_double_strategy()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `get_elapsed_idle_frames` | manual: `get_elapsed_idle_frames()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `get_elapsed_msec` | manual: `get_elapsed_msec()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `get_elapsed_physics_frames` | manual: `get_elapsed_physics_frames()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `get_elapsed_process_frames` | manual: `get_elapsed_process_frames()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `get_elapsed_sec` | manual: `get_elapsed_sec()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `get_elapsed_usec` | manual: `get_elapsed_usec()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `get_fail_count` | manual: `get_fail_count()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `get_logger` | manual: `get_logger()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `get_pass_count` | manual: `get_pass_count()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `get_pending_count` | manual: `get_pending_count()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `get_summary` | manual: `get_summary()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `get_summary_text` | manual: `get_summary_text()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `ignore_method_when_doubling` | manual: `ignore_method_when_doubling()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `is_failing` | manual: `is_failing()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `is_passing` | manual: `is_passing()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `partial_double` | blocked: Only `partial_double(...).new()` is auto-rewritten in v1. Other partial_double() forms need manual review. |
| gut | GutTest | `partial_double_singleton` | blocked: Singleton doubles need manual migration; no safe gdtest rewrite is applied. |
| gut | GutTest | `pause_before_teardown` | manual: `pause_before_teardown()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `register_inner_classes` | manual: `register_inner_classes()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `replace_node` | manual: `replace_node()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `reset_start_times` | manual: `reset_start_times()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `run_x_times` | manual: `run_x_times()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `set_double_strategy` | manual: `set_double_strategy()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `set_logger` | manual: `set_logger()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `simulate` | manual: `simulate()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `skip_if_godot_version_lt` | manual: `skip_if_godot_version_lt()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `skip_if_godot_version_ne` | manual: `skip_if_godot_version_ne()` comes from GUT and gdtest has no equivalent: replace it, or the file will not run. |
| gut | GutTest | `use_parameters` | blocked: use_parameters() is only rewritten as the default of a test's single parameter, `func test_x(p = use_parameters(cases)):`; convert this one by hand. |
