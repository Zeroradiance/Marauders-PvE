// C++ header-order proof: stdlib wrappers (#include_next) + atomics under clang cross
#include <cstdlib>
#include <atomic>
#include <memory>
#include <chrono>

__declspec(dllexport) long pve_add(long a, long b) {
  std::atomic_long x{0};
  return a + b + x.load();
}