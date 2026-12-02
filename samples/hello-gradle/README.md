# hello-gradle

The smallest app droidless builds: one module, one Java activity, no AndroidX. CI's `sample` job builds, checks and signs it with a throwaway key; its release signing config names a keystore that does not exist, so a build that succeeds proves droidless switched Gradle's signing off.
