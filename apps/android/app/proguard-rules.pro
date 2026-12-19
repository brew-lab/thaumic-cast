# R8 rules for the benchmark build (the release build is not minified yet).

# Core's JNI entry points are bound by name: Java_com_thaumiccast_android_core_NativeCore_*.
-keep class com.thaumiccast.android.core.NativeCore {
    native <methods>;
}
