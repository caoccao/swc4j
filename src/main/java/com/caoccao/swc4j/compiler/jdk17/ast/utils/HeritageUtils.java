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
import com.caoccao.swc4j.compiler.jdk17.TypeParameterScope;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.*;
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
    public static void registerInterface(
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
        if (typeInfo.getParentTypeInfos().stream().noneMatch(parent -> parent.getInternalName().equals(parentName))) {
            typeInfo.addParentTypeInfo(parentTypeInfo);
        }
    }

    /**
     * Resolve the type arguments once the declarations used by the parent are available.
     *
     * @param compiler       the compiler
     * @param typeInfo       the class or the interface
     * @param expr           the name of the parent with its type arguments
     * @param parentTypeInfo the parent
     * @throws Swc4jByteCodeCompilerException if the type cannot have the parent
     */
    public static void setInterfaceArguments(
            ByteCodeCompiler compiler, JavaTypeInfo typeInfo, Swc4jAstTsExprWithTypeArgs expr, JavaTypeInfo parentTypeInfo)
            throws Swc4jByteCodeCompilerException {
        String parentName = parentTypeInfo.getInternalName();
        checkTypeArguments(compiler, expr, parentTypeInfo, expr.getTypeArgs().map(typeArgs ->
                typeArgs.getParams()).orElse(List.of()));
        List<GenericTypeInfo.ElementType> typeArguments =
                complete(compiler, expr, parentTypeInfo,
                        compiler.getTypeResolver().toTypeArguments(expr.getTypeArgs()));
        if (!typeInfo.hasParentTypeArguments(parentName)) {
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

    public static List<GenericTypeInfo.ElementType> complete(
            ByteCodeCompiler compiler, ISwc4jAst ast, JavaTypeInfo typeInfo, List<GenericTypeInfo.ElementType> supplied)
            throws Swc4jByteCodeCompilerException {
        return typeInfo == null || !typeInfo.isDeclaredInTypeScript() ? supplied
                : complete(compiler, ast, typeInfo.getTypeParams(), supplied);
    }

    /**
     * Fill the gaps left by inference. A default can refer to an earlier inferred or defaulted type.
     *
     * @param compiler the compiler
     * @param parameters the declared type parameters
     * @param inferred the inferred types, updated with missing defaults
     * @param integers integer arguments that can still widen to a numeric default
     * @throws Swc4jByteCodeCompilerException if the default cannot be resolved
     */
    public static void applyDefaults(ByteCodeCompiler compiler, List<?> parameters,
                                     Map<Object, GenericTypeInfo.ElementType> inferred,
                                     Map<Object, GenericTypeInfo.ElementType> integers) throws Swc4jByteCodeCompilerException {
        if (parameters.stream().noneMatch(p -> p instanceof Swc4jAstTsTypeParam param
                && param.getDefault().isPresent() && !inferred.containsKey(param))) {
            return;
        }
        TypeParameterScope scope = new TypeParameterScope();
        for (Object parameter : parameters) {
            if (parameter instanceof Swc4jAstTsTypeParam param) {
                scope.addTypeParameter(param.getName().getSym(), null);
            }
        }
        var context = compiler.getMemory().getCompilationContext();
        context.pushTypeParameterScope(scope);
        try {
            for (Object parameter : parameters) {
                if (parameter instanceof Swc4jAstTsTypeParam param) {
                    String name = param.getName().getSym();
                    if (!inferred.containsKey(param) && param.getDefault().isPresent()) {
                        var fallback = compiler.getTypeResolver().resolveDefault(param);
                        var integer = integers.get(param);
                        inferred.put(param, integer == null || ArithmeticUtils.isUnknown(compiler, fallback)
                                || compiler.getMemberResolver().isNumericWidening(integer.type(), fallback.type())
                                ? fallback : integer);
                    }
                    if (inferred.containsKey(param)) {
                        scope.setTypeArgument(name, inferred.get(param));
                    }
                }
            }
        } finally {
            context.popTypeParameterScope();
        }
    }

    /** Check known structural bounds after inference and defaults, before the descriptors erase them. */
    public static void checkBounds(ByteCodeCompiler compiler, List<?> parameters,
                                   Map<Object, GenericTypeInfo.ElementType> arguments)
            throws Swc4jByteCodeCompilerException {
        if (parameters.stream().noneMatch(p -> p instanceof Swc4jAstTsTypeParam param
                && param.getConstraint().isPresent() && arguments.containsKey(param))) {
            return;
        }
        var context = compiler.getMemory().getCompilationContext();
        TypeParameterScope scope = new TypeParameterScope();
        // Bind the receiver first, so that a method parameter with the same name shadows it.
        arguments.forEach((key, type) -> {
            if (key instanceof Swc4jAstTsTypeParam param && !parameters.contains(key)) {
                scope.addTypeParameter(param.getName().getSym(), null);
                scope.setTypeArgument(param.getName().getSym(), type);
            }
        });
        for (Object parameter : parameters) {
            if (parameter instanceof Swc4jAstTsTypeParam param) {
                scope.addTypeParameter(param.getName().getSym(), null);
                scope.setTypeArgument(param.getName().getSym(), arguments.get(param));
            }
        }
        context.pushTypeParameterScope(scope);
        try {
            for (Object parameter : parameters) {
                if (!(parameter instanceof Swc4jAstTsTypeParam param) || param.getConstraint().isEmpty()) {
                    continue;
                }
                var value = arguments.get(param);
                if (value == null || ArithmeticUtils.isUnknown(compiler, value)) {
                    continue;
                }
                var constraint = param.getConstraint().get();
                var bound = compiler.getTypeResolver().toElementType(constraint);
                if ((bound.isKind(GenericTypeInfo.Kind.OBJECT) || bound.isKind(GenericTypeInfo.Kind.ARRAY)
                        || bound.isKind(GenericTypeInfo.Kind.TUPLE) || bound.isKind(GenericTypeInfo.Kind.RECORD))
                        && (!LiteralTypeUtils.isFittingType(compiler, value, bound)
                        || compiler.getInterfaceAdapterResolver().narrowsNumber(value, bound))) {
                    throw getException(compiler, param, "Type argument does not satisfy the constraint of " + param.getName().getSym());
                }
                if (bound.genericTypeInfo() != null && bound.genericTypeInfo().getLiterals() != null
                        && value.genericTypeInfo() != null && value.genericTypeInfo().getLiterals() != null
                        && !bound.genericTypeInfo().getLiterals().containsAll(value.genericTypeInfo().getLiterals())) {
                    throw getException(compiler, param, "Invalid literal argument for " + param.getName().getSym());
                }
            }
        } finally {
            context.popTypeParameterScope();
        }
    }

    /** Expand defaults in declaration order. An absent argument list retains raw or inferred types. */
    public static List<GenericTypeInfo.ElementType> complete(
            ByteCodeCompiler compiler, ISwc4jAst ast, List<?> parameters, List<GenericTypeInfo.ElementType> supplied)
            throws Swc4jByteCodeCompilerException {
        if (supplied.size() == parameters.size() || supplied.isEmpty() && parameters.stream().anyMatch(
                parameter -> !(parameter instanceof Swc4jAstTsTypeParam param) || param.getDefault().isEmpty())) {
            return supplied;
        }
        if (supplied.size() > parameters.size()) {
            throw getException(compiler, ast, "Expected at most " + parameters.size() + " type arguments, but got " + supplied.size());
        }
        List<GenericTypeInfo.ElementType> types = new ArrayList<>(supplied);
        TypeParameterScope scope = new TypeParameterScope();
        for (Object parameter : parameters) {
            if (parameter instanceof Swc4jAstTsTypeParam param) {
                scope.addTypeParameter(param.getName().getSym(), null);
            }
        }
        var context = compiler.getMemory().getCompilationContext();
        context.pushTypeParameterScope(scope);
        try {
            for (int i = 0; i < parameters.size(); i++) {
                if (!(parameters.get(i) instanceof Swc4jAstTsTypeParam param)
                        || i >= types.size() && param.getDefault().isEmpty()) {
                    throw getException(compiler, ast, "Missing type argument " + (i + 1));
                }
                if (i >= types.size()) {
                    types.add(compiler.getTypeResolver().resolveDefault(param));
                }
                scope.setTypeArgument(param.getName().getSym(), types.get(i));
            }
        } finally {
            if (!scope.isEmpty()) {
                context.popTypeParameterScope();
            }
        }
        return types;
    }

    /** Compare each shared ancestor in the context of the path leading to it. */
    public static void checkAncestors(ByteCodeCompiler compiler, ISwc4jAst ast, JavaTypeInfo typeInfo,
                                      Map<String, List<GenericTypeInfo.ElementType>> seen,
                                      Map<Object, GenericTypeInfo.ElementType> substitutions)
            throws Swc4jByteCodeCompilerException {
        for (JavaTypeInfo parent : typeInfo.getParentTypeInfos()) {
            String name = parent.getInternalName();
            var arguments = typeInfo.getParentTypeArguments(name).stream()
                    .map(type -> type.substitute(substitutions)).toList();
            var previous = seen.putIfAbsent(name, arguments);
            if (previous != null && !previous.equals(arguments)) {
                throw getException(compiler, ast, "Conflicting type arguments for ancestor " + parent.getAlias());
            }
            if (previous == null && parent.isDeclaredInTypeScript()) {
                Map<Object, GenericTypeInfo.ElementType> next = new HashMap<>();
                for (int i = 0; i < arguments.size(); i++) {
                    next.put(parent.getTypeParams().get(i), arguments.get(i));
                }
                checkAncestors(compiler, ast, parent, seen, next);
            }
        }
    }

    private static Swc4jByteCodeCompilerException getException(ByteCodeCompiler compiler, ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }
}
