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

import java.util.List;

/**
 * The callback of the methods of lists and arrays that visit the elements. A function with fewer parameters
 * ignores the rest.
 */
@FunctionalInterface
public interface ArrayCallback {
    /**
     * Visit an element.
     *
     * @param element the element
     * @param index   the index of the element
     * @param list    the list
     * @return the result, null if the function has none
     */
    Object call(Object element, int index, List<?> list);
}
