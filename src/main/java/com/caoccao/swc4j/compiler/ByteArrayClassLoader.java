/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler;

import java.util.HashMap;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Custom class loader that loads classes from in-memory bytecode.
 */
public class ByteArrayClassLoader extends ClassLoader {
    static {
        registerAsParallelCapable();
    }

    /**
     * Map of class names to bytecode.
     */
    protected final Map<String, byte[]> byteCodeMap;
    /**
     * Cache of loaded classes.
     */
    protected final Map<String, Class<?>> classMap;

    /**
     * Constructs a new bytecode class loader.
     *
     * @param byteCodeMap map of class names to bytecode
     * @param parent      the parent class loader
     */
    public ByteArrayClassLoader(Map<String, byte[]> byteCodeMap, ClassLoader parent) {
        super(parent);
        this.byteCodeMap = new HashMap<>(byteCodeMap);
        classMap = new ConcurrentHashMap<>();
    }

    /**
     * Finds and loads a class by name.
     *
     * @param name the fully qualified class name
     * @return the loaded class
     * @throws ClassNotFoundException if the class cannot be found
     */
    @Override
    protected Class<?> findClass(String name) throws ClassNotFoundException {
        // The JVM holds the same lock when it loads a class, so two threads cannot wait for each other
        synchronized (getClassLoadingLock(name)) {
            Class<?> cached = classMap.get(name);
            if (cached != null) {
                return cached;
            }
            byte[] bytes = byteCodeMap.get(name);
            Class<?> clazz = bytes != null
                    ? defineClass(name, bytes, 0, bytes.length)
                    : super.findClass(name);
            classMap.put(name, clazz);
            return clazz;
        }
    }

    /**
     * Gets a class by name. A generated class takes precedence over one of the same name on the parent classpath.
     *
     * @param name the fully qualified class name
     * @return the loaded class
     * @throws ClassNotFoundException if the class cannot be found
     */
    public Class<?> getClass(String name) throws ClassNotFoundException {
        return loadClass(name);
    }

    /**
     * Loads a class. The JVM calls this method if a generated class refers to another class, so the generated classes
     * refer to each other even if the parent class loader has a class of the same name.
     *
     * @param name    the fully qualified class name
     * @param resolve true to link the class
     * @return the loaded class
     * @throws ClassNotFoundException if the class cannot be found
     */
    @Override
    protected Class<?> loadClass(String name, boolean resolve) throws ClassNotFoundException {
        if (!byteCodeMap.containsKey(name)) {
            return super.loadClass(name, resolve);
        }
        synchronized (getClassLoadingLock(name)) {
            Class<?> clazz = findClass(name);
            if (resolve) {
                resolveClass(clazz);
            }
            return clazz;
        }
    }
}
