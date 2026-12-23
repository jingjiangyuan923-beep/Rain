#!/bin/zsh
set -eu
setopt extendedglob
cd "${0:A:h}"
swift build -c release
swiftc -D RAIN_TESTS -swift-version 5 -I .build/release .build/release/SwiftTerm.o Sources/Rain/(^main).swift Tests/*.swift -o .build/RainTests
.build/RainTests
