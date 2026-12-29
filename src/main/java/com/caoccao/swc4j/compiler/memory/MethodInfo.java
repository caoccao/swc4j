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

import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;

import java.util.List;
import java.util.Set;

/**
 * Stores metadata about a method for type inference.
 *
 * @param methodName the method name in the class file
 * @param descriptor the method descriptor (e.g., "()I" for a method returning int with no params)
 * @param returnType the return type descriptor (e.g., "I" for int, "Ljava/lang/String;" for String)
 * @param isStatic   whether the method is static
 * @param isVarArgs  whether the method accepts variable arguments (varargs)
 * @param isAbstract whether the method has no body
 * @param access     the access
 * @param signature  what the source code declares beyond the descriptor
 */
public record MethodInfo(
        String methodName,
        String descriptor,
        String returnType,
        boolean isStatic,
        boolean isVarArgs,
        boolean isAbstract,
        MemberAccess access,
        Signature signature) {
    /**
     * Constructs the info of a method whose descriptor says everything.
     *
     * @param methodName the method name
     * @param descriptor the method descriptor
     * @param returnType the return type descriptor
     * @param isStatic   whether the method is static
     * @param isVarArgs  whether the method accepts variable arguments (varargs)
     * @param isAbstract whether the method has no body
     * @param access     the access
     */
    public MethodInfo(
            String methodName,
            String descriptor,
            String returnType,
            boolean isStatic,
            boolean isVarArgs,
            boolean isAbstract,
            MemberAccess access) {
        this(methodName, descriptor, returnType, isStatic, isVarArgs, isAbstract, access, Signature.EMPTY);
    }

    /**
     * Constructs the info of a public method with a body.
     *
     * @param methodName the method name
     * @param descriptor the method descriptor
     * @param returnType the return type descriptor
     * @param isStatic   whether the method is static
     * @param isVarArgs  whether the method accepts variable arguments (varargs)
     */
    public MethodInfo(String methodName, String descriptor, String returnType, boolean isStatic, boolean isVarArgs) {
        this(methodName, descriptor, returnType, isStatic, isVarArgs, false, MemberAccess.PUBLIC);
    }

    /**
     * Get the parameter types of the descriptor.
     *
     * @return the parameter types including the parentheses
     */
    public String getParameterDescriptor() {
        return descriptor.substring(0, descriptor.indexOf(')') + 1);
    }

    /**
     * Check if the method only passes the default values of its missing parameters to another one.
     *
     * @return true if the compiler adds the method for parameters that a caller can omit
     */
    public boolean isDefaultOverload() {
        return signature.fullDescriptor != null;
    }

    /**
     * What the source code declares beyond the descriptor.
     *
     * @param fullDescriptor    the descriptor of the method with all parameters if this method is an overload for
     *                          omitted parameters, otherwise null
     * @param isReturningThis   true if the method returns its receiver
     * @param returnTypeInfo    the declared content of the returned collection or null
     * @param parameterTypeInfo the declared content of each parameter that is a collection, null for the others
     * @param defaultParameters the indexes of the parameters that have a default value
     */
    public record Signature(
            String fullDescriptor,
            boolean isReturningThis,
            GenericTypeInfo returnTypeInfo,
            List<GenericTypeInfo> parameterTypeInfo,
            Set<Integer> defaultParameters) {
        /**
         * The signature of a method that declares nothing beyond the descriptor.
         */
        public static final Signature EMPTY = new Signature(null, false, null, List.of(), Set.of());

        /**
         * Get the declared content of a parameter.
         *
         * @param index the index of the parameter
         * @return the type info or null
         */
        public GenericTypeInfo getParameterTypeInfo(int index) {
            return index < parameterTypeInfo.size() ? parameterTypeInfo.get(index) : null;
        }
    }
}
