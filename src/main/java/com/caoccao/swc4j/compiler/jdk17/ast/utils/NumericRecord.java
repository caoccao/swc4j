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

package com.caoccao.swc4j.compiler.jdk17.ast.utils;

import java.util.LinkedHashMap;
import java.util.Map;
import java.util.function.BiFunction;
import java.util.function.Function;

/** An ordered numeric record retains its key type even when empty or accessed through an erased reference. */
public final class NumericRecord extends LinkedHashMap<Object, Object> {
    private final Class<?> keyType;

    public NumericRecord(Class<?> keyType) {
        this.keyType = keyType;
    }

    private Object canonical(Object key) {
        return ObjectApiUtils.toKey(key, keyType);
    }

    @Override
    public Object compute(Object key, BiFunction<? super Object, ? super Object, ?> function) {
        return super.compute(canonical(key), function);
    }

    @Override
    public Object computeIfAbsent(Object key, Function<? super Object, ?> function) {
        return super.computeIfAbsent(canonical(key), function);
    }

    @Override
    public Object computeIfPresent(Object key, BiFunction<? super Object, ? super Object, ?> function) {
        return super.computeIfPresent(canonical(key), function);
    }

    @Override
    public boolean containsKey(Object key) {
        return super.containsKey(canonical(key));
    }

    @Override
    public Object get(Object key) {
        return super.get(canonical(key));
    }

    @Override
    public Object getOrDefault(Object key, Object fallback) {
        return super.getOrDefault(canonical(key), fallback);
    }

    @Override
    public Object merge(Object key, Object value, BiFunction<? super Object, ? super Object, ?> function) {
        return super.merge(canonical(key), value, function);
    }

    @Override
    public Object put(Object key, Object value) {
        return super.put(canonical(key), value);
    }

    @Override
    public Object putIfAbsent(Object key, Object value) {
        return super.putIfAbsent(canonical(key), value);
    }

    @Override
    public Object remove(Object key) {
        return super.remove(canonical(key));
    }

    @Override
    public boolean remove(Object key, Object value) {
        return super.remove(canonical(key), value);
    }

    @Override
    public Object replace(Object key, Object value) {
        return super.replace(canonical(key), value);
    }

    @Override
    public boolean replace(Object key, Object previous, Object value) {
        return super.replace(canonical(key), previous, value);
    }

    @Override
    public void putAll(Map<?, ?> values) {
        values.forEach(this::put);
    }
}
