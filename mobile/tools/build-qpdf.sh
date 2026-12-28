#!/usr/bin/env bash
# 안드로이드용 qpdf CLI 빌드 시험. 사용: build-qpdf.sh <abi> <원본 폴더> <빌드 폴더>
set -euo pipefail
ABI=$1; SRC=$2; OUT=$3
NDK=$HOME/Android/Sdk/ndk/28.2.13676358
CM=$HOME/Android/Sdk/cmake/3.22.1/bin
T=(-DCMAKE_TOOLCHAIN_FILE=$NDK/build/cmake/android.toolchain.cmake -DANDROID_ABI=$ABI -DANDROID_PLATFORM=android-29 -DCMAKE_BUILD_TYPE=Release -DCMAKE_MAKE_PROGRAM=$CM/ninja -G Ninja)
$CM/cmake -S $SRC/j/libjpeg-turbo-3.1.0 -B $OUT/j-$ABI "${T[@]}" -DENABLE_SHARED=0 -DCMAKE_INSTALL_PREFIX=$OUT/pre-$ABI -DCMAKE_ASM_FLAGS="--target=$([ $ABI = x86_64 ] && echo x86_64 || echo aarch64)-linux-android29" >/dev/null
$CM/cmake --build $OUT/j-$ABI --target install >/dev/null
$CM/cmake -S $SRC/q/qpdf-12.3.2 -B $OUT/q-$ABI "${T[@]}" -DBUILD_SHARED_LIBS=OFF -DBUILD_STATIC_LIBS=ON \
  -DPKG_CONFIG_EXECUTABLE=/bin/false -DREQUIRE_CRYPTO_NATIVE=ON -DUSE_IMPLICIT_CRYPTO=OFF -DBUILD_DOC=OFF \
  -DLIBJPEG_H_PATH=$OUT/pre-$ABI/include -DLIBJPEG_LIB_PATH=$OUT/pre-$ABI/lib/libjpeg.a \
  -DZLIB_H_PATH=$NDK/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/include -DZLIB_LIB_PATH=$NDK/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/lib/$([ $ABI = x86_64 ] && echo x86_64 || echo aarch64)-linux-android/29/libz.so \
  -DCMAKE_EXE_LINKER_FLAGS="-static-libstdc++ -Wl,-z,max-page-size=16384"
$CM/cmake --build $OUT/q-$ABI --target qpdf
