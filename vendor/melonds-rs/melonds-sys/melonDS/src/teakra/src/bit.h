#pragma once

#include <limits>
#include <type_traits>
#ifdef _MSC_VER
#include <intrin.h>
#endif

namespace std20 {

// A simple (and not very correct) implementation of C++20's std::log2p1
template <class T>
constexpr T log2p1(T x) noexcept {
    static_assert(std::is_integral_v<T> && std::is_unsigned_v<T>);
    if (x == 0)
        return 0;
#if defined(_MSC_VER) && (defined(_M_X64) || defined(_M_ARM64))
    unsigned long index = 0;
    _BitScanReverse64(&index, x);
    return static_cast<T>(index) + 1;
#elif defined(_MSC_VER)
    // _BitScanReverse64 does not exist on 32-bit targets.
    unsigned long index = 0;
    const unsigned long long wide = x;
    if (wide >> 32) {
        _BitScanReverse(&index, static_cast<unsigned long>(wide >> 32));
        index += 32;
    } else {
        _BitScanReverse(&index, static_cast<unsigned long>(wide));
    }
    return static_cast<T>(index) + 1;
#else
    return static_cast<T>(std::numeric_limits<unsigned long long>::digits - __builtin_clzll(x));
#endif
}

} // namespace std20
