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

package com.caoccao.swc4j.compiler.jdk17;

import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstStr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstTsEnumMemberId;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTsEnumDecl;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsEnumMember;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.memory.FieldInfo;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * Collects enum declarations and registers them in the scoped enum registry.
 */
public final class EnumCollector {
    private final ByteCodeCompiler compiler;

    /**
     * Constructs an EnumCollector with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public EnumCollector(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    private static void addMethod(
            JavaTypeInfo typeInfo, String name, String paramDescriptor, String returnDescriptor, boolean isStatic) {
        typeInfo.addMethod(name, new MethodInfo(
                name, "(" + paramDescriptor + ")" + returnDescriptor, returnDescriptor, isStatic, false));
    }

    /**
     * Converts a TypeScript enum member name to the Java enum constant naming convention.
     * <p>
     * TypeScript {@code Up, Down} becomes Java {@code UP, DOWN}.
     *
     * @param tsName the TypeScript enum member name
     * @return the Java enum constant name
     */
    public static String toJavaConstantName(String tsName) {
        return tsName.toUpperCase();
    }

    /**
     * Collect an enum with its members and its methods.
     *
     * @param declaration the declaration
     * @param enumDecl    the enum
     * @throws Swc4jByteCodeCompilerException if two members have the same Java name
     */
    public void collect(DeclarationCollector.Declaration declaration, Swc4jAstTsEnumDecl enumDecl)
            throws Swc4jByteCodeCompilerException {
        String enumName = enumDecl.getId().getSym();
        String qualifiedName = declaration.getQualifiedName(enumName);
        List<Swc4jAstTsEnumMember> members = enumDecl.getMembers();
        Map<String, Integer> memberOrdinals = new LinkedHashMap<>();

        // Java enums always have sequential ordinals starting from 0, regardless of explicit values.
        // Explicit values in TypeScript enums are ignored for switch statement purposes.
        int ordinal = 0;
        for (Swc4jAstTsEnumMember member : members) {
            ISwc4jAstTsEnumMemberId memberId = member.getId();
            String memberName = memberId instanceof Swc4jAstIdent ident ? ident.getSym() : memberId.toString();

            // Store the sequential ordinal (Java enums always use 0, 1, 2, ...)
            memberOrdinals.put(memberName, ordinal);
            ordinal++;
        }

        // Register in the scoped Java class registry as an enum type
        JavaTypeInfo enumTypeInfo =
                compiler.getMemory().getScopedJavaTypeRegistry().registerEnum(qualifiedName, memberOrdinals);

        // Register every enum member as a public static field so that Color.Green resolves to the
        // generated constant. The field is keyed by the TypeScript name and carries the Java name.
        String enumDescriptor = "L" + qualifiedName.replace('.', '/') + ";";
        Map<String, String> javaConstantNames = new LinkedHashMap<>();
        for (String memberName : memberOrdinals.keySet()) {
            String javaConstantName = toJavaConstantName(memberName);
            String conflictingName = javaConstantNames.put(javaConstantName, memberName);
            if (conflictingName != null) {
                throw new Swc4jByteCodeCompilerException(
                        compiler.getMemory().getScopedSourceCode().getSourceCode(),
                        enumDecl,
                        "Enum members '" + conflictingName + "' and '" + memberName + "' of enum " + enumName +
                                " both map to the Java constant " + javaConstantName);
            }
            enumTypeInfo.addField(memberName, new FieldInfo(javaConstantName, enumDescriptor, true));
        }

        // Register the simple name as an alias in the scoped type registry
        // This allows the enum to be referenced by its simple name within its declaration scope
        enumTypeInfo.setExported(declaration.isExported());
        enumTypeInfo.addParentTypeInfo(new JavaTypeInfo("Enum", "java.lang", ConstantJavaType.JAVA_LANG_ENUM));
        boolean isStringEnum = !members.isEmpty() && members.get(0).getInit()
                .map(init -> AstUtils.stripParentheses(init) instanceof Swc4jAstStr).orElse(false);
        String valueDescriptor = isStringEnum ? ConstantJavaType.LJAVA_LANG_STRING : ConstantJavaType.ABBR_INTEGER;
        addMethod(enumTypeInfo, "fromValue", valueDescriptor, enumDescriptor, true);
        addMethod(enumTypeInfo, ConstantJavaMethod.METHOD_GET_VALUE, "", valueDescriptor, false);
        addMethod(enumTypeInfo, ConstantJavaMethod.METHOD_VALUE_OF, ConstantJavaType.LJAVA_LANG_STRING, enumDescriptor, true);
        addMethod(enumTypeInfo, ConstantJavaMethod.METHOD_VALUES, "", ConstantJavaType.ARRAY_PREFIX + enumDescriptor, true);
        if (declaration.isExported()) {
            compiler.getMemory().getScopedTypeAliasRegistry().registerAlias(enumName, qualifiedName);
        }
        compiler.getMemory().getScopedTypeAliasRegistry().registerAlias(qualifiedName, qualifiedName);
    }
}
