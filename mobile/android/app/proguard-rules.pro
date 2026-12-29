-keep class ai.onnxruntime.** { *; }
-keep class org.opencv.** { *; }
# 문서 스캐너(ML Kit): 이름으로 만들어 쓰는 클래스라 지우면 실행 중 NullPointerException 이 난다
-keep class com.google.mlkit.** { *; }
-keep class com.google.android.gms.internal.mlkit_** { *; }
-keep class * implements com.google.firebase.components.ComponentRegistrar { *; }
