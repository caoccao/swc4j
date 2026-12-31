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
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstAssignPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstRestPat;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeAnn;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParam;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParamDecl;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypePredicate;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.*;
import java.util.stream.Collectors;

/**
 * Creates the metadata of methods, constructors, functions and interface methods from their parameters.
 */
public final class MethodSignatureUtils {
    private MethodSignatureUtils() {
    }

    /**
     * Get the signature of a method and the signatures of the overloads for its omitted parameters.
     *
     * @param compiler        the compiler
     * @param jvmName         the name of the method in the class file
     * @param pats            the parameters
     * @param returnTypeInfo  the return type info
     * @param isStatic        true if the method is static
     * @param isAbstract      true if the method has no body
     * @param access          the access
     * @param isReturningThis true if the method returns its receiver
     * @param typeParams      the type parameters
     * @param returnType      the annotation of the result or null
     * @return the signatures, the method itself first
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static List<MethodInfo> getSignatures(
            ByteCodeCompiler compiler,
            String jvmName,
            List<? extends ISwc4jAstPat> pats,
            ReturnTypeInfo returnTypeInfo,
            boolean isStatic,
            boolean isAbstract,
            MemberAccess access,
            boolean isReturningThis,
            Optional<Swc4jAstTsTypeParamDecl> typeParams,
            Optional<Swc4jAstTsTypeAnn> returnType) throws Swc4jByteCodeCompilerException {
        TypeResolver typeResolver = compiler.getTypeResolver();
        String returnDescriptor = TypeConversionUtils.getReturnDescriptor(returnTypeInfo);
        List<String> paramTypes = new ArrayList<>();
        List<GenericTypeInfo> paramTypeInfos = new ArrayList<>();
        Set<Integer> defaultParameters = new TreeSet<>();
        Set<Integer> nullableDefaults = new TreeSet<>();
        List<Integer> overloadCounts = new ArrayList<>();
        for (int i = 0; i < pats.size(); i++) {
            ISwc4jAstPat pat = pats.get(i);
            if (typeResolver.isOmittable(pats, i)) {
                overloadCounts.add(i);
            }
            if (pat instanceof Swc4jAstAssignPat assignPat) {
                defaultParameters.add(i);
                if (typeResolver.isNullable(typeResolver.getTypeAnn(assignPat.getLeft()))) {
                    nullableDefaults.add(i);
                }
            }
            if (isAbstract && typeResolver.isOptional(pat) && typeResolver.isNullable(typeResolver.getTypeAnn(pat))) {
                // An adapter passes null on, because it is no missing argument
                nullableDefaults.add(i);
            }
            GenericTypeInfo.ElementType paramType = typeResolver.extractParameterElementType(pat);
            paramTypes.add(paramType.type());
            paramTypeInfos.add(paramType.genericTypeInfo());
        }
        boolean isVarArgs = !pats.isEmpty() && pats.get(pats.size() - 1) instanceof Swc4jAstRestPat;
        List<Swc4jAstTsTypeParam> methodTypeParams =
                typeParams.map(Swc4jAstTsTypeParamDecl::getParams).orElse(List.of());
        String fullDescriptor = "(" + String.join("", paramTypes) + ")" + returnDescriptor;
        List<MethodInfo> methodInfos = new ArrayList<>();
        methodInfos.add(new MethodInfo(jvmName, fullDescriptor, returnDescriptor, isStatic, isVarArgs, isAbstract, access,
                new MethodInfo.Signature(null, isReturningThis, returnTypeInfo.genericTypeInfo(),
                        Collections.unmodifiableList(paramTypeInfos), defaultParameters, methodTypeParams,
                        getTypeGuard(compiler, pats, returnType), nullableDefaults)));
        for (int count : overloadCounts) {
            Set<Integer> overloadNullableDefaults = isAbstract
                    ? nullableDefaults.stream().filter(index -> index < count).collect(Collectors.toSet()) : Set.of();
            methodInfos.add(new MethodInfo(
                    jvmName, "(" + String.join("", paramTypes.subList(0, count)) + ")" + returnDescriptor,
                    returnDescriptor, isStatic, false, false, access,
                    new MethodInfo.Signature(fullDescriptor, isReturningThis, returnTypeInfo.genericTypeInfo(),
                            Collections.unmodifiableList(paramTypeInfos.subList(0, count)), Set.of(),
                            methodTypeParams, null, overloadNullableDefaults)));
        }
        return methodInfos;
    }

    /**
     * Get the type that the result true of a function gives to one of its parameters.
     *
     * @param compiler   the compiler
     * @param pats       the parameters
     * @param returnType the annotation of the result
     * @return the type guard or null if the result is no type predicate
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static MethodInfo.TypeGuard getTypeGuard(
            ByteCodeCompiler compiler, List<? extends ISwc4jAstPat> pats, Optional<Swc4jAstTsTypeAnn> returnType)
            throws Swc4jByteCodeCompilerException {
        if (returnType.isPresent() && returnType.get().getTypeAnn() instanceof Swc4jAstTsTypePredicate typePredicate
                && typePredicate.getParamName() instanceof Swc4jAstIdent ident) {
            for (int i = 0; i < pats.size(); i++) {
                if (ident.getSym().equals(compiler.getTypeResolver().extractParameterName(pats.get(i)))) {
                    return new MethodInfo.TypeGuard(i, typePredicate.getTypeAnn().isEmpty()
                            ? null : compiler.getTypeResolver().toValueType(typePredicate.getTypeAnn()),
                            typePredicate.isAsserts());
                }
            }
        }
        return null;
    }
}
