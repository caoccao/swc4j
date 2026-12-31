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

package com.caoccao.swc4j.compiler.asm;

/**
 * Answers questions about classes that may not be loadable yet, because they are being compiled.
 */
@FunctionalInterface
public interface ClassHierarchy {
    /**
     * Get the most specific class that two classes have in common.
     *
     * @param internalName1 the internal name of the first class
     * @param internalName2 the internal name of the second class
     * @return the internal name of the common superclass, which is java/lang/Object for interfaces
     */
    String getCommonSuperClass(String internalName1, String internalName2);
}
