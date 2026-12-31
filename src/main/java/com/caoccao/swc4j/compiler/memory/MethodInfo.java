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
     * Check for a method that every class inherits from Object.
     *
     * @return true for the public equality, hashing and text methods
     */
    public boolean isObjectMethod() {
        return switch (methodName) {
            case "toString" -> descriptor.equals("()Ljava/lang/String;");
            case "hashCode" -> descriptor.equals("()I");
            case "equals" -> descriptor.equals("(Ljava/lang/Object;)Z");
            default -> false;
        };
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
     * Get the type of the result.
     *
     * @return the type
     */
    public GenericTypeInfo.ElementType getReturnElementType() {
        return new GenericTypeInfo.ElementType(returnType, signature.returnTypeInfo());
    }

    /**
     * Has the class an overload that gets a mask of the undefined arguments.
     *
     * @return true : yes, false : no, because only the last parameter has a default value and no class can override the
     * method
     */
    public boolean hasMaskedOverload() {
        boolean isOverridable = !isStatic && access != MemberAccess.PRIVATE && !"<init>".equals(methodName);
        return isOverridable ? !signature.defaultParameters.isEmpty() : signature.hasInnerDefaultParameter();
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
     * Get the same method with other parameter types.
     *
     * @param newDescriptor the descriptor
     * @return the method
     */
    public MethodInfo withDescriptor(String newDescriptor) {
        return new MethodInfo(
                methodName, newDescriptor, returnType, isStatic, isVarArgs, isAbstract, access, signature);
    }

    /**
     * Get the same method with another name in the class file.
     *
     * @param name the name
     * @return the method
     */
    public MethodInfo withName(String name) {
        return new MethodInfo(name, descriptor, returnType, isStatic, isVarArgs, isAbstract, access, signature);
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
     * @param typeParams        the type parameters of the method, which are type variables for a method of a Java class
     * @param typeGuard         the type that the result true gives to a parameter or null
     * @param nullableDefaults  the indexes of the parameters with a default value whose declared type contains null, and the
     *                          ones of the optional parameters of an abstract method
     */
    public record Signature(
            String fullDescriptor,
            boolean isReturningThis,
            GenericTypeInfo returnTypeInfo,
            List<GenericTypeInfo> parameterTypeInfo,
            Set<Integer> defaultParameters,
            List<?> typeParams,
            TypeGuard typeGuard,
            Set<Integer> nullableDefaults) {
        /**
         * The signature of a method that declares nothing beyond the descriptor.
         */
        public static final Signature EMPTY = new Signature(null, false, null, List.of(), Set.of(), List.of(), null);

        /**
         * Constructs a signature without parameters whose default value does not replace null.
         *
         * @param fullDescriptor    the descriptor of the method with all parameters or null
         * @param isReturningThis   true if the method returns its receiver
         * @param returnTypeInfo    the declared content of the returned collection or null
         * @param parameterTypeInfo the declared content of each parameter
         * @param defaultParameters the indexes of the parameters that have a default value
         * @param typeParams        the type parameters of the method
         * @param typeGuard         the type that the result true gives to a parameter or null
         */
        public Signature(
                String fullDescriptor,
                boolean isReturningThis,
                GenericTypeInfo returnTypeInfo,
                List<GenericTypeInfo> parameterTypeInfo,
                Set<Integer> defaultParameters,
                List<?> typeParams,
                TypeGuard typeGuard) {
            this(fullDescriptor, isReturningThis, returnTypeInfo, parameterTypeInfo, defaultParameters, typeParams,
                    typeGuard, Set.of());
        }

        /**
         * Get the declared content of a parameter.
         *
         * @param index the index of the parameter
         * @return the type info or null
         */
        public GenericTypeInfo getParameterTypeInfo(int index) {
            return index < parameterTypeInfo.size() ? parameterTypeInfo.get(index) : null;
        }

        /**
         * Can an argument that is undefined select the default value of a parameter although later arguments have
         * values.
         *
         * @return true : yes, false : no
         */
        public boolean hasInnerDefaultParameter() {
            return fullDescriptor == null
                    && defaultParameters.stream().anyMatch(index -> index < parameterTypeInfo.size() - 1);
        }
    }

    /**
     * The type that a function such as {@code (x: S): x is A} gives to its argument.
     *
     * @param index       the index of the parameter
     * @param elementType the type, or null if the function asserts that the argument is true
     * @param isAsserted  true if the function only returns if the argument has the type
     */
    public record TypeGuard(int index, GenericTypeInfo.ElementType elementType, boolean isAsserted) {
    }
}
