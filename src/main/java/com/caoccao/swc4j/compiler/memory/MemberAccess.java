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

package com.caoccao.swc4j.compiler.memory;

import com.caoccao.swc4j.ast.enums.Swc4jAstAccessibility;

import java.util.Optional;

/**
 * The access of a field, a method or a constructor.
 */
public enum MemberAccess {
    PRIVATE(0x0002),
    PROTECTED(0x0004),
    PUBLIC(0x0001);

    private final int accessFlag;

    MemberAccess(int accessFlag) {
        this.accessFlag = accessFlag;
    }

    /**
     * Get the access of a member from its modifier. A member without a modifier is public.
     *
     * @param accessibility the modifier
     * @return the access
     */
    public static MemberAccess of(Optional<Swc4jAstAccessibility> accessibility) {
        if (accessibility.isEmpty()) {
            return PUBLIC;
        }
        return switch (accessibility.get()) {
            case Public -> PUBLIC;
            case Protected -> PROTECTED;
            case Private -> PRIVATE;
        };
    }

    /**
     * Get the access flag of the class file.
     *
     * @return the access flag
     */
    public int getAccessFlag() {
        return accessFlag;
    }
}
