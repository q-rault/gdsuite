#include "register_types.h"

#include "core/error/error_macros.h"
#include "core/object/callable_mp.h"
#include "core/object/class_db.h"
#include "core/os/os.h"
#include "scene/2d/node_2d.h"
#include "scene/main/scene_tree.h"

#include <array>
#include <chrono>
#include <cstdio>

namespace {

constexpr int LEAVES = 64;
constexpr int WARMUPS = 2;
constexpr int SAMPLES = 7;

enum class Workload {
	LOCAL_READ,
	CACHED_READ,
	LEAF_WRITE,
	ANCESTOR_WRITE,
	ANCESTOR_WRITE_READ,
	SPARSE_WRITE_READ,
};

struct Case {
	Workload workload;
	const char *name;
};

constexpr Case CASES[] = {
	{ Workload::LOCAL_READ, "local_read" },
	{ Workload::CACHED_READ, "cached_global_read" },
	{ Workload::LEAF_WRITE, "leaf_write" },
	{ Workload::ANCESTOR_WRITE, "ancestor_write" },
	{ Workload::ANCESTOR_WRITE_READ, "ancestor_write_read" },
	{ Workload::SPARSE_WRITE_READ, "sparse_ancestor_write_read" },
};

Point2 leaf_position(int index) {
	return Point2(index + 1, -(index + 1));
}

int64_t position_value(const Point2 &position) {
	return int64_t(position.x) + 2 * int64_t(position.y);
}

struct Fixture {
	Node2D *ancestor = memnew(Node2D);
	std::array<Node2D *, LEAVES> leaves;

	Fixture(Node &owner, int depth) {
		owner.add_child(ancestor);
		auto *parent = ancestor;
		for (int i = 1; i < depth; ++i) {
			auto *next = memnew(Node2D);
			next->set_position(Point2(3, 5));
			parent->add_child(next);
			parent = next;
		}
		for (int i = 0; i < LEAVES; ++i) {
			auto *leaf = memnew(Node2D);
			leaf->set_position(leaf_position(i));
			parent->add_child(leaf);
			leaves[i] = leaf;
		}
		// Prime the global cache for every leaf and ancestor.
		for (const auto *leaf : leaves) {
			(void)leaf->get_global_position();
		}
	}

	~Fixture() { memdelete(ancestor); }
};

template <bool Global, int WriteInterval = 0>
int64_t read_sweeps(const Fixture &fixture, int rounds) {
	int64_t checksum = 0;
	for (int round = 0; round < rounds; ++round) {
		if constexpr (WriteInterval != 0) {
			if (round % WriteInterval == 0) {
				int x = (round / WriteInterval) % 2 == 0 ? 1 : -1;
				fixture.ancestor->set_position(Point2(x, 0));
			}
		}
		for (const auto *leaf : fixture.leaves) {
			if constexpr (Global) {
				checksum += position_value(leaf->get_global_position());
			} else {
				checksum += position_value(leaf->get_position());
			}
		}
	}
	return checksum;
}

int64_t run_workload(Workload workload, const Fixture &fixture, int rounds) {
	switch (workload) {
		case Workload::LOCAL_READ:
			return read_sweeps<false>(fixture, rounds);
		case Workload::CACHED_READ:
			return read_sweeps<true>(fixture, rounds);
		case Workload::LEAF_WRITE:
			for (int round = 0; round < rounds; ++round) {
				for (int i = 0; i < LEAVES; ++i) {
					fixture.leaves[i]->set_position(leaf_position(i) + Point2(round % 2 == 0 ? 1 : -1, 0));
				}
			}
			return 0;
		case Workload::ANCESTOR_WRITE:
			for (int round = 0; round < rounds; ++round) {
				fixture.ancestor->set_position(Point2(round % 2 == 0 ? 1 : -1, 0));
			}
			return 0;
		case Workload::ANCESTOR_WRITE_READ:
			return read_sweeps<true, 1>(fixture, rounds);
		case Workload::SPARSE_WRITE_READ:
			return read_sweeps<true, 16>(fixture, rounds);
	}
	return 0;
}

bool valid_result(Workload workload, const Fixture &fixture, int depth, int rounds, int64_t checksum) {
	int leaf_x = 0;
	int ancestor_x = 0;
	int write_interval = 0;
	int64_t expected_checksum = 0;
	const int64_t local_sum = -LEAVES * (LEAVES + 1) / 2;
	const int64_t global_sum = local_sum + 13 * (depth - 1) * LEAVES;
	switch (workload) {
		case Workload::LOCAL_READ:
			expected_checksum = local_sum * rounds;
			break;
		case Workload::CACHED_READ:
			expected_checksum = global_sum * rounds;
			break;
		case Workload::LEAF_WRITE:
			leaf_x = rounds % 2 == 0 ? -1 : 1;
			break;
		case Workload::ANCESTOR_WRITE:
			ancestor_x = rounds % 2 == 0 ? -1 : 1;
			break;
		case Workload::ANCESTOR_WRITE_READ:
			write_interval = 1;
			break;
		case Workload::SPARSE_WRITE_READ:
			write_interval = 16;
			break;
	}
	if (write_interval != 0) {
		// Complete positive/negative pairs cancel. Only the final pair's tail contributes.
		const int tail = rounds % (2 * write_interval);
		const int extra_positive = tail <= write_interval ? tail : 2 * write_interval - tail;
		expected_checksum = global_sum * rounds + LEAVES * extra_positive;
		ancestor_x = ((rounds - 1) / write_interval) % 2 == 0 ? 1 : -1;
	}
	if (checksum != expected_checksum || fixture.ancestor->get_position() != Point2(ancestor_x, 0)) {
		return false;
	}
	for (int i = 0; i < LEAVES; ++i) {
		const Point2 local = leaf_position(i) + Point2(leaf_x, 0);
		const Point2 global = local + Point2(ancestor_x + 3 * (depth - 1), 5 * (depth - 1));
		if (fixture.leaves[i]->get_position() != local || fixture.leaves[i]->get_global_position() != global) {
			return false;
		}
	}
	return true;
}

class Node2DBenchmark : public Node {
	GDCLASS(Node2DBenchmark, Node);

	void run() {
		const auto args = OS::get_singleton()->get_cmdline_user_args();
		const String rounds_arg = args.size() == 1 ? args.front()->get() : String();
		const int64_t count = rounds_arg.is_valid_int() ? rounds_arg.to_int() : 0;
		if (count < 1 || count > 65536) {
			ERR_PRINT("Expected one round count between 1 and 65536.");
			get_tree()->quit(1);
			return;
		}
		const int rounds = int(count);

		for (int depth : { 1, 4, 16 }) {
			for (const auto &test : CASES) {
				for (int sample = -WARMUPS; sample < SAMPLES; ++sample) {
					const Fixture fixture(*this, depth);
					const auto start = std::chrono::steady_clock::now();
					const auto checksum = run_workload(test.workload, fixture, rounds);
					const auto stop = std::chrono::steady_clock::now();
					if (!valid_result(test.workload, fixture, depth, rounds, checksum)) {
						ERR_PRINT(vformat("Node2D benchmark validation failed for %s at depth %d, sample %d.", test.name, depth, sample));
						get_tree()->quit(1);
						return;
					}
					const auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(stop - start).count();
					std::printf("sample,%s,%d,%d,%d,%d,%lld,%lld\n", test.name, depth, LEAVES, rounds, sample, static_cast<long long>(ns), static_cast<long long>(checksum));
				}
			}
		}
		get_tree()->quit();
	}

protected:
	static void _bind_methods() {}

	void _notification(int p_what) {
		if (p_what == NOTIFICATION_READY) {
			callable_mp(this, &Node2DBenchmark::run).call_deferred();
		}
	}
};

} // namespace

void initialize_node2d_bench_module(ModuleInitializationLevel p_level) {
	if (p_level == MODULE_INITIALIZATION_LEVEL_SCENE) {
		GDREGISTER_CLASS(Node2DBenchmark);
	}
}

void uninitialize_node2d_bench_module(ModuleInitializationLevel) {}
