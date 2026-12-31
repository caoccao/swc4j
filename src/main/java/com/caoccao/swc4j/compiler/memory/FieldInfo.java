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

import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;

import java.util.Optional;

/**
 * Stores metadata about a class field.
 *
 * @param name            the field name in the class file
 * @param descriptor      the JVM type descriptor (e.g., "I" for int, "Ljava/lang/String;" for String)
 * @param isStatic        whether the field is static
 * @param initializer     optional initial value expression
 * @param access          the access
 * @param isReadonly      whether only the class itself can set the field while it creates the instance or the class
 * @param genericTypeInfo the declared content of a collection or null
 * @param declaration     the declaration if the type was inferred from the initial value, otherwise null
 * @param inheritedField  the field of a superclass that this field declares again or null
 */
public record FieldInfo(
        String name,
        String descriptor,
        boolean isStatic,
        Optional<ISwc4jAstExpr> initializer,
        MemberAccess access,
        boolean isReadonly,
        GenericTypeInfo genericTypeInfo,
        ISwc4jAst declaration,
        MemberResolver.ResolvedField inheritedField) {
    /**
     * Constructs the info of a public field without an initial value.
     *
     * @param name       the field name
     * @param descriptor the field type descriptor
     * @param isStatic   whether the field is static
     */
    public FieldInfo(String name, String descriptor, boolean isStatic) {
        this(name, descriptor, isStatic, Optional.empty(), MemberAccess.PUBLIC, false, null, null, null);
    }
}
