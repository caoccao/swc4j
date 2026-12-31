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


package com.caoccao.swc4j.compiler.jdk17.ast.clazz;

import com.caoccao.swc4j.ast.clazz.Swc4jAstClass;
import com.caoccao.swc4j.ast.clazz.Swc4jAstClassMethod;
import com.caoccao.swc4j.ast.clazz.Swc4jAstFunction;
import com.caoccao.swc4j.ast.clazz.Swc4jAstPrivateMethod;
import com.caoccao.swc4j.ast.enums.Swc4jAstMethodKind;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstClassMember;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.ClassCollector;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.MethodGenerationUtils;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.memory.PropertyInfo;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;

/**
 * Processes class methods, generating JVM method bytecode.
 */
public final class ClassMethodProcessor extends BaseAstProcessor<Swc4jAstClassMethod> {
    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public ClassMethodProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    /**
     * Get the name of a getter or a setter in the class file.
     *
     * @param compiler    the compiler
     * @param classWriter the writer of the class
     * @param name        the name of the property
     * @param kind        the kind of the accessor
     * @return the method name
     */
    static String getAccessorName(
            ByteCodeCompiler compiler, ClassWriter classWriter, String name, Swc4jAstMethodKind kind) {
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry()
                .resolveByInternalName(classWriter.getClassName());
        PropertyInfo propertyInfo = typeInfo.getProperty(name);
        boolean isSetter = kind == Swc4jAstMethodKind.Setter;
        MethodInfo accessor = propertyInfo == null ? null : isSetter ? propertyInfo.setter() : propertyInfo.getter();
        // If the type could not be collected, the generation reports the error
        return accessor != null ? accessor.methodName()
                : isSetter ? JvmNameUtils.getSetterName(name) : JvmNameUtils.getGetterName(name, false);
    }

    /**
     * Get the methods with a body that a class declares for a name in the class file.
     *
     * @param compiler the compiler
     * @param clazz the class
     * @param name  the name in the class file
     * @return the functions
     * @throws Swc4jByteCodeCompilerException if a method name cannot be resolved
     */
    static List<Swc4jAstFunction> getDeclaredFunctions(ByteCodeCompiler compiler, Swc4jAstClass clazz, String name)
            throws Swc4jByteCodeCompilerException {
        List<Swc4jAstFunction> functions = new ArrayList<>();
        if (clazz != null) {
            for (ISwc4jAstClassMember member : clazz.getBody()) {
                if (member instanceof Swc4jAstClassMethod classMethod
                        && classMethod.getKind() == Swc4jAstMethodKind.Method
                        && name.equals(JvmNameUtils.encode(AstUtils.extractPropertyName(compiler, classMethod.getKey())))) {
                    functions.add(classMethod.getFunction());
                } else if (member instanceof Swc4jAstPrivateMethod privateMethod
                        && privateMethod.getKind() == Swc4jAstMethodKind.Method
                        && name.equals(ClassCollector.getPrivateMethodName(clazz, privateMethod.getKey().getName()))) {
                    functions.add(privateMethod.getFunction());
                }
            }
            functions.removeIf(function -> function.getBody().isEmpty());
        }
        return functions;
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstClassMethod classMethod,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        // An overload signature has no code, only its implementation does
        if (classMethod.getFunction().getBody().isEmpty() && !classMethod.isAbstract()) {
            return;
        }
        String propertyName = AstUtils.extractPropertyName(compiler, classMethod.getKey());
        String name = classMethod.getKind() == Swc4jAstMethodKind.Method
                ? compiler.getMemory().getScopedJavaTypeRegistry()
                .resolveByInternalName(classWriter.getClassName()).getJvmName(classMethod)
                : getAccessorName(compiler, classWriter, propertyName, classMethod.getKind());
        int accessFlags = MemberAccess.of(classMethod.getAccessibility()).getAccessFlag()
                | (classMethod.isStatic() ? MethodGenerationUtils.ACC_STATIC : 0)
                | (classMethod.isAbstract() ? MethodGenerationUtils.ACC_ABSTRACT : 0);
        MethodGenerationUtils.generateFunction(compiler, classWriter, classMethod.getFunction(), accessFlags, name,
                getDeclaredFunctions(compiler, classMethod.getParent(Swc4jAstClass.class).orElse(null),
                        JvmNameUtils.encode(propertyName)), classMethod);
    }
}
