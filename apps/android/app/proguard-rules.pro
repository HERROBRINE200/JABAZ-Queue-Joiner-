# Keep Kotlin serialization models and contracts
-keepattributes *Annotation*, InnerClasses
-keep class kotlinx.serialization.json.** { *; }
-keep class com.jabaz.queuejoiner.shared.** { *; }
-keepclassmembers class com.jabaz.queuejoiner.shared.** { *; }
