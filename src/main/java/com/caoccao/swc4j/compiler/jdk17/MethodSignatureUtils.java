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

import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstAssignPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstRestPat;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.*;

/**
 * Creates the metadata of methods, constructors, functions and interface methods from their parameters.
 */
public final class MethodSignatureUtils {
    private MethodSignatureUtils() {
    }

    /**
     * Get the signatures of a method: the method itself, and one overload for each group of parameters that a call can
     * omit.
     *
     * @param compiler        the compiler
     * @param jvmName         the name in the class file
     * @param pats            the parameters
     * @param returnTypeInfo  the return type
     * @param isStatic        true for a static method
     * @param isAbstract      true for a method without a body
     * @param access          the access
     * @param isReturningThis true if the method returns its receiver
     * @return the method with all parameters, followed by the overloads
     * @throws Swc4jByteCodeCompilerException if a type cannot be resolved
     */
    public static List<MethodInfo> getSignatures(
            ByteCodeCompiler compiler,
            String jvmName,
            List<? extends ISwc4jAstPat> pats,
            ReturnTypeInfo returnTypeInfo,
            boolean isStatic,
            boolean isAbstract,
            MemberAccess access,
            boolean isReturningThis) throws Swc4jByteCodeCompilerException {
        TypeResolver typeResolver = compiler.getTypeResolver();
        String returnDescriptor = TypeConversionUtils.getReturnDescriptor(returnTypeInfo);
        List<String> paramTypes = new ArrayList<>();
        List<GenericTypeInfo> paramTypeInfos = new ArrayList<>();
        Set<Integer> defaultParameters = new TreeSet<>();
        List<Integer> overloadCounts = new ArrayList<>();
        for (int i = 0; i < pats.size(); i++) {
            ISwc4jAstPat pat = pats.get(i);
            if (typeResolver.isOmittable(pat)) {
                overloadCounts.add(i);
            }
            if (pat instanceof Swc4jAstAssignPat) {
                defaultParameters.add(i);
            }
            paramTypes.add(typeResolver.extractParameterType(pat));
            paramTypeInfos.add(pat instanceof Swc4jAstRestPat ? null : typeResolver.extractGenericTypeInfo(
                    typeResolver.getTypeAnn(VariableAnalyzer.getParameterPattern(pat))));
        }
        boolean isVarArgs = !pats.isEmpty() && pats.get(pats.size() - 1) instanceof Swc4jAstRestPat;
        String fullDescriptor = "(" + String.join("", paramTypes) + ")" + returnDescriptor;
        List<MethodInfo> methodInfos = new ArrayList<>();
        methodInfos.add(new MethodInfo(jvmName, fullDescriptor, returnDescriptor, isStatic, isVarArgs, isAbstract, access,
                new MethodInfo.Signature(null, isReturningThis, returnTypeInfo.genericTypeInfo(),
                        Collections.unmodifiableList(paramTypeInfos), defaultParameters)));
        for (int count : overloadCounts) {
            methodInfos.add(new MethodInfo(
                    jvmName, "(" + String.join("", paramTypes.subList(0, count)) + ")" + returnDescriptor,
                    returnDescriptor, isStatic, false, false, access,
                    new MethodInfo.Signature(fullDescriptor, isReturningThis, returnTypeInfo.genericTypeInfo(),
                            Collections.unmodifiableList(paramTypeInfos.subList(0, count)), Set.of())));
        }
        return methodInfos;
    }
}
