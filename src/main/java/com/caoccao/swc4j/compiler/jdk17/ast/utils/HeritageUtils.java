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

import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstTsType;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsExprWithTypeArgs;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParam;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;
import java.util.stream.Stream;

/**
 * Checks and adds the types that a class or an interface extends or implements.
 */
public final class HeritageUtils {
    private HeritageUtils() {
    }

    /**
     * Add an interface that a class implements or an interface extends. The class file has each interface once.
     *
     * @param compiler       the compiler
     * @param typeInfo       the class or the interface
     * @param expr           the name of the parent with its type arguments
     * @param parentTypeInfo the parent
     * @throws Swc4jByteCodeCompilerException if the type cannot have the parent
     */
    public static void addInterface(
            ByteCodeCompiler compiler, JavaTypeInfo typeInfo, Swc4jAstTsExprWithTypeArgs expr, JavaTypeInfo parentTypeInfo)
            throws Swc4jByteCodeCompilerException {
        String parentName = parentTypeInfo.getInternalName();
        Class<?> clazz = parentTypeInfo.isDeclaredInTypeScript() ? null
                : compiler.getMemory().getClassResolver().resolveOrNull(parentName.replace('/', '.'));
        if (clazz != null && clazz.isSealed() && Stream.of(clazz.getPermittedSubclasses()).noneMatch(
                subclass -> subclass.getName().equals(typeInfo.getInternalName().replace('/', '.')))) {
            throw getException(compiler, expr, "The interface " + clazz.getName() + " is sealed and does not permit "
                    + typeInfo.getAlias() + " as a subtype");
        }
        checkTypeArguments(compiler, expr, parentTypeInfo, expr.getTypeArgs().map(typeArgs ->
                typeArgs.getParams()).orElse(List.of()));
        List<GenericTypeInfo.ElementType> typeArguments =
                compiler.getTypeResolver().toTypeArguments(expr.getTypeArgs());
        if (typeInfo.getParentTypeInfos().stream().noneMatch(parent -> parent.getInternalName().equals(parentName))) {
            typeInfo.addParentTypeInfo(parentTypeInfo);
            typeInfo.setParentTypeArguments(parentName, typeArguments);
        } else if (!typeArguments.equals(typeInfo.getParentTypeArguments(parentName))) {
            throw getException(compiler, expr, "The type " + typeInfo.getAlias() + " cannot have the parent "
                    + parentTypeInfo.getAlias() + " with different type arguments");
        }
    }

    /**
     * Check the number of the type arguments of a class or an interface. A type without type arguments is a raw type.
     *
     * @param compiler the compiler
     * @param ast      the AST node to report an error at
     * @param typeInfo the class or the interface
     * @param typeArgs the type arguments
     * @throws Swc4jByteCodeCompilerException if the number is wrong
     */
    public static void checkTypeArguments(
            ByteCodeCompiler compiler, ISwc4jAst ast, JavaTypeInfo typeInfo, List<ISwc4jAstTsType> typeArgs)
            throws Swc4jByteCodeCompilerException {
        if (typeArgs.isEmpty()) {
            return;
        }
        int maxCount;
        int minCount;
        if (typeInfo.isDeclaredInTypeScript()) {
            List<Swc4jAstTsTypeParam> typeParams = typeInfo.getTypeParams();
            maxCount = typeParams.size();
            minCount = maxCount;
            while (minCount > 0 && typeParams.get(minCount - 1).getDefault().isPresent()) {
                minCount--;
            }
        } else {
            Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(
                    typeInfo.getInternalName().replace('/', '.'));
            if (clazz == null) {
                return;
            }
            maxCount = clazz.getTypeParameters().length;
            minCount = maxCount;
        }
        if (typeArgs.size() < minCount || typeArgs.size() > maxCount) {
            throw getException(compiler, ast, "The type " + typeInfo.getInternalName().replace('/', '.') + " needs "
                    + (minCount == maxCount ? "" : minCount + " to ") + maxCount + " type arguments, but got "
                    + typeArgs.size());
        }
    }

    private static Swc4jByteCodeCompilerException getException(ByteCodeCompiler compiler, ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }
}
