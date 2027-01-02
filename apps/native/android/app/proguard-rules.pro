# JNA and what UniFFI generates find each other by name.
-dontwarn java.awt.*
-keep class com.sun.jna.** { *; }
-keep class app.y3p.rust.** { *; }
-keep class app.y3p.read.rust.** { *; }
